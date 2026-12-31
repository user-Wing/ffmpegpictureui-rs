// PictureUiEngineHost — headless bridge between the GPUI front end and the
// original FFmpegPictureUI conversion/color engine. Everything that decodes,
// transforms pixels, writes ICC/CICP/PNG cICP/GainMap metadata or encodes goes
// through the original C# services (QueueProcessor / GainMapComposeService).

using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using FfmpegGui.Models;
using FfmpegGui.Services;

namespace PictureUiEngineHost;

internal sealed class ToolsSpec
{
    public string? FfmpegDirectory { get; set; }
    public string? ExifToolPath { get; set; }
    public string? JxlLibDir { get; set; }
    public string? WindowsArtifactsDir { get; set; }
    public string? DngToolPath { get; set; }
    public string? PngOptimizerPath { get; set; }
    public string? CjxlPath { get; set; }
    public string? CjpegliPath { get; set; }
    public string? AvifencPath { get; set; }
    public string? JxrPath { get; set; }
    public string? CacheDirectory { get; set; }
    public int Priority { get; set; } = 3;
    public bool AutoUseSimd { get; set; } = false;
}

internal sealed class JobSpec
{
    public string InputPath { get; set; } = "";
    public string OutputPath { get; set; } = "";
    public string? InputBaseDir { get; set; }
    public bool ReplaceSource { get; set; }
    public string? GainMapReferencePath { get; set; }
}

internal sealed class ComposeSpec
{
    public string SdrPath { get; set; } = "";
    public string HdrPath { get; set; } = "";
    public string OutputPath { get; set; } = "";
    public string Format { get; set; } = "jpg";
    public string Encoder { get; set; } = "cjpegli";
    public string Metadata { get; set; } = "iso";
    public int BaseQuality { get; set; } = 90;
    public int GainQuality { get; set; } = 75;
    public int PeakNits { get; set; }
    public bool MultiChannel { get; set; } = true;
    public int Downsample { get; set; } = 2;
    public string BaseGamut { get; set; } = "srgb";
}

internal sealed class Spec
{
    public string Mode { get; set; } = "convert";
    public JsonElement? Preset { get; set; }
    public JobSpec? Job { get; set; }
    public ComposeSpec? Compose { get; set; }
    public ToolsSpec? Tools { get; set; }
}

internal static class Program
{
    private static TextWriter _proto = Console.Out;
    private static readonly object _emitLock = new();
    private static readonly JsonSerializerOptions _jsonIn = new()
    {
        PropertyNameCaseInsensitive = true,
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
    };
    private static readonly JsonSerializerOptions _jsonOut = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
    };

    private static void Emit(Dictionary<string, object?> evt)
    {
        var line = JsonSerializer.Serialize(evt, _jsonOut);
        lock (_emitLock)
        {
            _proto.WriteLine(line);
            _proto.Flush();
        }
    }

    private static void EmitLog(string line) => Emit(new() { ["type"] = "log", ["line"] = line });

    private static void EmitStatus(string? status) => Emit(new() { ["type"] = "status", ["status"] = status ?? "" });

    private static void EmitDone(bool ok, string? status, int? exitCode, string? error = null, string? command = null, string? output = null)
        => Emit(new()
        {
            ["type"] = "done", ["ok"] = ok, ["status"] = status ?? "", ["exitCode"] = exitCode,
            ["error"] = error, ["command"] = command, ["output"] = output,
        });

    private static void Diag(string message)
    {
        try { Console.Error.WriteLine(message); } catch { }
    }

    private static int Main(string[] args)
    {
        try { Console.OutputEncoding = new UTF8Encoding(false); } catch { }
        _proto = Console.Out;
        try { Console.SetOut(Console.Error); } catch { }

        try
        {
            if (args.Contains("--selfcheck")) { ConfigureEngine(null); return SelfCheck(); }
            var idx = Array.IndexOf(args, "--spec");
            if (idx < 0 || idx + 1 >= args.Length)
            {
                Diag("usage: PictureUiEngineHost --spec <spec.json> | --selfcheck");
                return 2;
            }
            var specPath = args[idx + 1];
            var spec = JsonSerializer.Deserialize<Spec>(File.ReadAllText(specPath, Encoding.UTF8), _jsonIn)
                       ?? throw new InvalidOperationException("无法解析任务规格");
            ConfigureEngine(spec.Tools);
            return spec.Mode switch
            {
                "compose" => RunCompose(spec).GetAwaiter().GetResult(),
                "preview" => RunPreview(spec),
                _ => RunConvert(spec).GetAwaiter().GetResult(),
            };
        }
        catch (Exception ex)
        {
            Diag("FATAL: " + ex);
            EmitDone(false, "宿主异常", null, ex.GetType().Name + ": " + ex.Message);
            return 2;
        }
    }

    private static void ConfigureEngine(ToolsSpec? t)
    {
        var empty = Path.Combine(Path.GetTempPath(), $"pictureui-host-empty-{Environment.ProcessId}-{Guid.NewGuid():N}.json");
        File.WriteAllText(empty, "{}", new UTF8Encoding(false));
        AppSettingsService.Load(empty);
        try { File.Delete(empty); } catch { }
        var s = AppSettingsService.Current;
        s.OutputDirectory = null;
        s.CloseToTray = false;
        s.EnableIpcServer = false;
        s.GpuAcceleration = false;
        s.AutoUseSimdBinaries = t?.AutoUseSimd ?? false;
        s.MaxQueueSize = 128;
        s.FfmpegPriority = Math.Clamp(t?.Priority ?? 3, 0, 5);
        s.PreserveInputFolderStructure = false;
        s.EnableMaxDimension = false;
        if (!string.IsNullOrWhiteSpace(t?.CacheDirectory)) s.CacheDirectory = t.CacheDirectory;
        if (!string.IsNullOrWhiteSpace(t?.FfmpegDirectory)) { s.FfmpegDirectory = t.FfmpegDirectory; s.FfmpegDirectoryAuto = false; }
        if (!string.IsNullOrWhiteSpace(t?.ExifToolPath)) s.ExifToolPath = t.ExifToolPath;
        if (!string.IsNullOrWhiteSpace(t?.JxlLibDir)) s.JxlLibDir = t.JxlLibDir;
        if (!string.IsNullOrWhiteSpace(t?.WindowsArtifactsDir)) s.WindowsArtifactsDir = t.WindowsArtifactsDir;
        if (!string.IsNullOrWhiteSpace(t?.DngToolPath)) s.DngToolPath = t.DngToolPath;
        if (!string.IsNullOrWhiteSpace(t?.PngOptimizerPath)) s.PngOptimizerPath = t.PngOptimizerPath;
        if (!string.IsNullOrWhiteSpace(t?.CjxlPath)) s.CjxlPath = t.CjxlPath;
        if (!string.IsNullOrWhiteSpace(t?.CjpegliPath)) s.CjpegliPath = t.CjpegliPath;
        if (!string.IsNullOrWhiteSpace(t?.AvifencPath)) s.AvifencPath = t.AvifencPath;
        if (!string.IsNullOrWhiteSpace(t?.JxrPath)) s.JxrPath = t.JxrPath;

        // PLAN discovery is driven by FFMPEGGUI_PLAN_DIR (set by the GPUI worker).
        try
        {
            var res = PlatformServices.EnsureFfmpegDirectoryResolved();
            foreach (var m in res.Messages) Diag(m);
        }
        catch (Exception ex) { Diag("ffmpeg-dir: " + ex.Message); }
        try { ExternalToolsDetector.EnsureAllDetected(msg => Diag(msg)); } catch (Exception ex) { Diag("detect: " + ex.Message); }
        Diag($"tools: ffmpeg={s.FfmpegPath} plan={PlatformServices.PlanFolderPath} cjxl={CjxlService.IsAvailable} cjpegli={CjpegliService.IsAvailable} djxl={DjxlService.IsAvailable} jxr={JxrService.IsAvailable} exiftool={ExifToolService.IsAvailable} raw={RawService.IsAvailable}");
        if (DiagSink is not null) { /* no-op: diag only */ }
    }

    private static TextWriter? DiagSink => null;

    private static FfmpegOptions BuildOptions(PresetData p)
    {
        var o = new FfmpegOptions();
        o.ApplyPresetData(p);
        var fmt = (p.Format ?? o.Format ?? "").Trim().TrimStart('.').ToLowerInvariant();
        // The GUI normally derives these runtime flags while collecting controls;
        // ApplyPresetData intentionally does not carry them.
        if (fmt.Length > 0) o.Format = fmt;
        if (p.UseAdvancedColor != true)
        {
            o.ColorToneMap = "none";
            o.ColorToneMapExplicit = false;
            o.ColorEngine = "auto";
        }
        else
        {
            var tm = (p.ColorToneMap ?? "").Trim().ToLowerInvariant();
            if (tm.Length == 0 || tm == "auto") { o.ColorToneMap = "none"; o.ColorToneMapExplicit = false; }
            else if (tm == "none") { o.ColorToneMap = "none"; o.ColorToneMapExplicit = true; }
            else { o.ColorToneMap = tm; o.ColorToneMapExplicit = false; }
            var eng = (p.ColorEngine ?? "").Trim().ToLowerInvariant();
            o.ColorEngine = eng.Length == 0 ? "auto" : eng;
        }
        if (!string.IsNullOrWhiteSpace(p.ColorGamutMap)) o.ColorGamutMap = p.ColorGamutMap.Trim().ToLowerInvariant();
        if (o.EncoderBackend == EncoderBackend.Cjxl && p.CjxlEffort.HasValue) o.JxlEffort = p.CjxlEffort.Value;
        o.StripDescriptiveExplicitly = o.MetadataMode == MetadataMode.StripAll
            || o.StripExifGps || o.StripExifTime || o.StripExifCamera || o.StripExifAll || o.StripXmp;
        if (o.JpegGainMap)
        {
            // ApplyPresetData fills the dedicated fields already; keep base gamut canonical.
            o.JpegGainMapBaseGamut = string.Equals(p.JpegGainMapBaseGamut, "bt2020", StringComparison.OrdinalIgnoreCase) ? "bt2020" : "srgb";
        }
        return o;
    }

    private static PresetData ParsePreset(JsonElement el)
    {
        // Rust serializes optional knobs as explicit JSON nulls. The original
        // PresetData schema has non-nullable value types with meaningful
        // initializers (Concurrency=2, CjpegliProgressiveId=-1, ...), so drop
        // null members and let the original defaults apply.
        if (JsonNode.Parse(el.GetRawText()) is JsonObject obj)
        {
            foreach (var key in obj.Where(kv => kv.Value is null).Select(kv => kv.Key).ToList()) obj.Remove(key);
            return obj.Deserialize<PresetData>(_jsonIn) ?? new PresetData();
        }
        return new PresetData();
    }

    private static bool Failed(QueueItem item)
        => item.HasError || item.Status == "失败"
           || (item.Status != null && item.Status.Contains("降级", StringComparison.Ordinal));

    private static async Task<int> RunConvert(Spec spec)
    {
        var job = spec.Job ?? throw new InvalidOperationException("缺少 Job");
        if (spec.Preset is not { } presetEl) throw new InvalidOperationException("缺少 Preset");
        var preset = ParsePreset(presetEl);
        var options = BuildOptions(preset);
        var item = new QueueItem
        {
            InputPath = job.InputPath,
            OutputPath = job.OutputPath,
            InputBaseDir = job.InputBaseDir,
            ReplaceSource = job.ReplaceSource,
            GainMapReferencePath = job.GainMapReferencePath,
            Options = options,
        };
        var stopped = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        var processor = new QueueProcessor(_ => { }, natural => stopped.TrySetResult(natural));
        processor.Add(item);
        if (!processor.Start(1))
        {
            EmitDone(false, "启动失败", null, "原版队列处理器拒绝启动（上一轮尚未退出）");
            return 2;
        }
        processor.StopAfterCurrentQueue();

        var seenLen = 0;
        var carry = new StringBuilder();
        var lastStatus = "";
        void Poll()
        {
            var status = item.Status ?? "";
            if (status != lastStatus) { lastStatus = status; EmitStatus(status); }
            string log;
            try { log = item.Log; } catch { return; }
            if (log.Length < seenLen) { seenLen = 0; carry.Clear(); }
            if (log.Length == seenLen) return;
            var tail = log.Substring(seenLen);
            // Keep an incomplete final line for the next poll.
            var lastNl = tail.LastIndexOf('\n');
            if (lastNl < 0) { carry.Append(tail); seenLen = log.Length; return; }
            var chunk = tail.Substring(0, lastNl).Replace("\r\n", "\n").Replace('\r', '\n');
            carry.Append(tail.Substring(lastNl + 1));
            if (carry.Length > 0)
            {
                chunk = (chunk.Length > 0 ? chunk + "\n" : "") + carry.ToString();
                carry.Clear();
            }
            foreach (var line in chunk.Split('\n'))
                if (line.Length > 0 || chunk.Contains("\n\n")) EmitLog(line.TrimEnd('\r'));
            seenLen = log.Length - (tail.Length - lastNl - 1);
        }

        while (!stopped.Task.IsCompleted)
        {
            Poll();
            var done = await Task.WhenAny(stopped.Task, Task.Delay(80)).ConfigureAwait(false);
            if (done == stopped.Task) break;
        }
        Poll();
        await Task.Delay(120).ConfigureAwait(false);
        Poll();
        if (carry.Length > 0) { EmitLog(carry.ToString().TrimEnd('\r', '\n')); carry.Clear(); }
        // Flush anything appended after the last poll.
        var finalLog = item.Log;
        if (finalLog.Length > seenLen)
        {
            foreach (var line in finalLog.Substring(seenLen).Split('\n'))
                if (line.TrimEnd('\r').Length > 0) EmitLog(line.TrimEnd('\r'));
        }
        var failed = Failed(item);
        var ok = !failed && (item.ExitCode == 0 || item.IsCompleted);
        string? err = null;
        if (!ok)
        {
            var lines = finalLog.Split('\n').Where(l => l.Trim().Length > 0).TakeLast(12);
            err = $"原版引擎任务失败：{item.Status}" + (finalLog.Length > 0 ? "\n" + string.Join("\n", lines) : "");
        }
        EmitDone(ok, item.Status, item.ExitCode, err, item.Command, item.OutputPath);
        return ok ? 0 : 1;
    }

    private static async Task<int> RunCompose(Spec spec)
    {
        var c = spec.Compose ?? throw new InvalidOperationException("缺少 Compose");
        var fmt = (c.Format ?? "jpg").Trim().ToLowerInvariant();
        var ext = fmt is "avif" or "jxl" ? fmt : "jpg";
        var options = new FfmpegOptions
        {
            Format = ext,
            GainMapCompose = true,
            GainMapComposePeakNits = c.PeakNits,
            GainMapComposeMultiChannel = c.MultiChannel,
            Quality = Math.Clamp(c.BaseQuality, 0, 100),
            JpegGainMapQuality = Math.Clamp(c.GainQuality, 0, 100),
            JpegGainMapDownsample = Math.Clamp(c.Downsample, 1, 16),
            JpegGainMapBaseGamut = string.Equals(c.BaseGamut, "bt2020", StringComparison.OrdinalIgnoreCase) ? "bt2020" : "srgb",
            GainMapComposeEncoder = c.Encoder,
            GainMapComposeMetadata = string.IsNullOrWhiteSpace(c.Metadata) ? "iso" : c.Metadata.Trim().ToLowerInvariant(),
        };
        EmitStatus("处理中");
        var carry = new StringBuilder();
        var carryLock = new object();
        void OnLog(string text)
        {
            if (string.IsNullOrEmpty(text)) return;
            // FfmpegRunner raises the callback from both stdout and stderr reader
            // threads; StringBuilder is not thread-safe, so serialise the carry.
            lock (carryLock)
            {
                carry.Append(text.Replace("\r\n", "\n"));
                while (true)
                {
                    var s = carry.ToString();
                    var nl = s.IndexOf('\n');
                    if (nl < 0) break;
                    var line = s.Substring(0, nl).TrimEnd('\r');
                    carry.Clear();
                    carry.Append(s.Substring(nl + 1));
                    if (line.Length > 0) EmitLog(line);
                }
            }
        }
        bool ok;
        string? err = null;
        try
        {
            ok = await GainMapComposeService.ComposeAsync(c.SdrPath, c.HdrPath, c.OutputPath, options, OnLog, CancellationToken.None).ConfigureAwait(false);
            if (!ok) err = "原版 GainMapComposeService 返回失败（详见上方日志）";
        }
        catch (Exception ex)
        {
            ok = false;
            err = ex.GetType().Name + ": " + ex.Message;
            EmitLog("❌ " + err);
        }
        lock (carryLock)
        {
            if (carry.Length > 0) { EmitLog(carry.ToString().TrimEnd('\r', '\n')); carry.Clear(); }
        }
        EmitDone(ok, ok ? "已完成" : "失败", ok ? 0 : 1, err, "[GainMap合成] GainMapComposeService（SDR 底图 + HDR 参考）", c.OutputPath);
        return ok ? 0 : 1;
    }

    private static int RunPreview(Spec spec)
    {
        try
        {
            var job = spec.Job ?? throw new InvalidOperationException("缺少 Job");
            if (spec.Preset is not { } presetEl) throw new InvalidOperationException("缺少 Preset");
            var preset = ParsePreset(presetEl);
            var options = BuildOptions(preset);
            var item = new QueueItem
            {
                InputPath = job.InputPath, OutputPath = job.OutputPath, InputBaseDir = job.InputBaseDir,
                ReplaceSource = job.ReplaceSource, GainMapReferencePath = job.GainMapReferencePath, Options = options,
            };
            var mi = typeof(FfmpegGui.MainWindow).GetMethod("BuildQueueItemCommand", BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public);
            string cmd;
            if (mi != null) cmd = (string?)mi.Invoke(null, new object[] { item }) ?? "";
            else cmd = FfmpegCommandBuilder.BuildArguments(options, job.InputPath, job.OutputPath);
            Emit(new() { ["type"] = "preview", ["command"] = cmd });
            return 0;
        }
        catch (Exception ex)
        {
            var inner = ex is TargetInvocationException tie && tie.InnerException != null ? tie.InnerException : ex;
            Emit(new() { ["type"] = "preview_error", ["error"] = inner.GetType().Name + ": " + inner.Message });
            return 1;
        }
    }

    private static int SelfCheck()
    {
        var s = AppSettingsService.Current;
        Emit(new()
        {
            ["type"] = "selfcheck",
            ["plan"] = PlatformServices.PlanFolderPath ?? "",
            ["ffmpeg"] = s.FfmpegDirectory ?? "",
            ["ffmpegPath"] = s.FfmpegPath,
            ["cjxl"] = CjxlService.IsAvailable, ["cjxlPath"] = CjxlService.DetectedPath ?? "",
            ["djxl"] = DjxlService.IsAvailable, ["djxlPath"] = DjxlService.DetectedPath ?? "",
            ["cjpegli"] = CjpegliService.IsAvailable, ["cjpegliPath"] = CjpegliService.DetectedPath ?? "",
            ["jxr"] = JxrService.IsAvailable, ["jxrPath"] = JxrService.DetectedPath ?? "",
            ["exiftool"] = ExifToolService.IsAvailable, ["exiftoolPath"] = ExifToolService.DetectedPath ?? "",
            ["dngtool"] = RawService.IsAvailable, ["dngtoolPath"] = RawService.DetectedPath ?? "",
            ["avifenc"] = PlatformServices.ResolveAvifencPath() ?? "",
            ["pngOptimizer"] = s.PngOptimizerPath ?? "",
        });
        return 0;
    }
}
