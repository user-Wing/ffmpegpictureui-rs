//! Native Windows notification-area icon with a small context menu:
//! show main window / pause-resume queue / exit.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug)]
pub enum TrayAction {
    TogglePause,
}

pub struct TrayHandle {
    pub rx: std::sync::mpsc::Receiver<TrayAction>,
    pub available: Arc<AtomicBool>,
    pub host_hwnd: isize,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::{null, null_mut};
    use std::sync::mpsc::Sender;
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
        GetCursorPos, GetMessageW, LoadIconW, PostMessageW, RegisterClassW, SetForegroundWindow,
        ShowWindow, TrackPopupMenu, TranslateMessage, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    };

    const WM_APP: u32 = 0x8000;
    const WM_TRAY: u32 = WM_APP + 17;
    const WM_RBUTTONUP: usize = 0x0205;
    const WM_LBUTTONDBLCLK: usize = 0x0203;
    const SW_SHOW: i32 = 5;
    const ID_SHOW: usize = 1;
    const ID_PAUSE: usize = 2;
    const ID_EXIT: usize = 3;

    struct Ctx {
        main_hwnd: isize,
        close_flag: Arc<AtomicBool>,
        tx: Mutex<Sender<TrayAction>>,
        icon_added: AtomicBool,
    }

    static CTX: OnceLock<Ctx> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn show_main(hwnd: isize) {
        if hwnd != 0 {
            ShowWindow(hwnd as HWND, SW_SHOW);
            SetForegroundWindow(hwnd as HWND);
        }
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_TRAY => {
                let event = (lparam as usize) & 0xFFFF;
                let ctx = CTX.get();
                if event == WM_LBUTTONDBLCLK {
                    if let Some(c) = ctx { show_main(c.main_hwnd); }
                } else if event == WM_RBUTTONUP {
                    let Some(c) = ctx else { return 0 };
                    let menu = CreatePopupMenu();
                    if menu.is_null() { return 0; }
                    let s1 = wide("显示主窗口");
                    let s2 = wide("暂停 / 继续队列");
                    let s3 = wide("退出");
                    AppendMenuW(menu, 0, ID_SHOW, s1.as_ptr());
                    AppendMenuW(menu, 0, ID_PAUSE, s2.as_ptr());
                    AppendMenuW(menu, 0, 0x800, std::ptr::null());
                    AppendMenuW(menu, 0, ID_EXIT, s3.as_ptr());
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    let cmd = TrackPopupMenu(menu, 0x0100 | 0x0002, pt.x, pt.y, 0, hwnd, null());
                    PostMessageW(hwnd, 0, 0, 0);
                    DestroyMenu(menu);
                    match cmd as usize {
                        ID_SHOW => show_main(c.main_hwnd),
                        ID_PAUSE => { let _ = c.tx.lock().map(|tx| tx.send(TrayAction::TogglePause)); }
                        ID_EXIT => {
                            c.close_flag.store(false, Ordering::SeqCst);
                            if c.main_hwnd != 0 {
                                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(c.main_hwnd as HWND, 0x0010, 0, 0);
                            }
                        }
                        _ => {}
                    }
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn start(main_hwnd: isize, close_flag: Arc<AtomicBool>) -> Option<TrayHandle> {
        let (tx, rx) = std::sync::mpsc::channel();
        let available = Arc::new(AtomicBool::new(false));
        let available_thread = available.clone();
        let (hwnd_tx, hwnd_rx) = std::sync::mpsc::channel::<isize>();
        thread::Builder::new().name("pictureui-tray".into()).spawn(move || unsafe {
            let hinstance = GetModuleHandleW(null());
            let class_name = wide("FfmpegPictureUiTrayClass");
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);
            let title = wide("PictureUiTrayHost");
            let host = CreateWindowExW(
                0, class_name.as_ptr(), title.as_ptr(), WS_OVERLAPPEDWINDOW,
                0, 0, 0, 0, null_mut(), null_mut(), hinstance, null(),
            );
            if host.is_null() {
                let _ = hwnd_tx.send(0);
                return;
            }
            let ctx = CTX.get_or_init(|| Ctx {
                main_hwnd, close_flag: close_flag.clone(), tx: Mutex::new(tx.clone()), icon_added: AtomicBool::new(false),
            });
            let _ = ctx;
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = host;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = LoadIconW(null_mut(), 32512 as *const u16);
            let tip: Vec<u16> = "FFmpegPictureUI · GPUI".encode_utf16().collect();
            for (i, c) in tip.iter().take(127).enumerate() { nid.szTip[i] = *c; }
            let ok = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
            CTX.get().unwrap().icon_added.store(ok, Ordering::SeqCst);
            available_thread.store(ok, Ordering::SeqCst);
            let _ = hwnd_tx.send(host as isize);
            if !ok {
                return;
            }
            let mut msg = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }).ok()?;
        let host_hwnd = hwnd_rx.recv_timeout(std::time::Duration::from_millis(1500)).unwrap_or(0);
        Some(TrayHandle { rx, available, host_hwnd })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn start(_main_hwnd: isize, _close_flag: Arc<AtomicBool>) -> Option<TrayHandle> { None }
}

pub fn start(main_hwnd: isize, close_flag: Arc<AtomicBool>) -> Option<TrayHandle> {
    imp::start(main_hwnd, close_flag)
}
