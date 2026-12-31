//! Native file dialogs run on rfd's own STA thread and report back into GPUI.
use gpui::{Context, Window, WindowId};
use rfd::{AsyncFileDialog, FileHandle};
use std::{cell::RefCell, collections::HashSet, path::PathBuf};

thread_local! {
    static OPEN: RefCell<HashSet<WindowId>> = RefCell::default();
}

fn show<T: 'static, P: 'static>(
    dialog: AsyncFileDialog,
    w: &mut Window,
    cx: &mut Context<T>,
    pick: impl AsyncFnOnce(AsyncFileDialog) -> Option<P> + 'static,
    accept: impl FnOnce(&mut T, P, &mut Window, &mut Context<T>) + 'static,
) {
    let id = w.window_handle().window_id();
    if !OPEN.with_borrow_mut(|windows| windows.insert(id)) {
        return;
    }
    let dialog = dialog.set_parent(w);
    cx.spawn_in(w, async move |this, cx| {
        let result = pick(dialog).await;
        OPEN.with_borrow_mut(|windows| windows.remove(&id));
        if let Some(result) = result {
            let _ = this.update_in(cx, |s, w, cx| {
                accept(s, result, w, cx);
                cx.notify();
            });
        }
    })
    .detach();
}

fn path(file: FileHandle) -> PathBuf { file.path().to_owned() }

pub fn file<T: 'static>(
    dialog: AsyncFileDialog,
    w: &mut Window,
    cx: &mut Context<T>,
    accept: impl FnOnce(&mut T, PathBuf, &mut Window, &mut Context<T>) + 'static,
) {
    show(dialog, w, cx, async |d| d.pick_file().await.map(path), accept);
}

pub fn files<T: 'static>(
    dialog: AsyncFileDialog,
    w: &mut Window,
    cx: &mut Context<T>,
    accept: impl FnOnce(&mut T, Vec<PathBuf>, &mut Window, &mut Context<T>) + 'static,
) {
    show(dialog, w, cx, async |d| d.pick_files().await.map(|v| v.into_iter().map(path).collect()), accept);
}

pub fn folder<T: 'static>(
    dialog: AsyncFileDialog,
    w: &mut Window,
    cx: &mut Context<T>,
    accept: impl FnOnce(&mut T, PathBuf, &mut Window, &mut Context<T>) + 'static,
) {
    show(dialog, w, cx, async |d| d.pick_folder().await.map(path), accept);
}

pub fn save<T: 'static>(
    dialog: AsyncFileDialog,
    w: &mut Window,
    cx: &mut Context<T>,
    accept: impl FnOnce(&mut T, PathBuf, &mut Window, &mut Context<T>) + 'static,
) {
    show(dialog, w, cx, async |d| d.save_file().await.map(path), accept);
}
