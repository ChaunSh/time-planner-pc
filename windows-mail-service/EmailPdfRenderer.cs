using System.Diagnostics;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;

namespace CoursePlanner.MailService;

/// <summary>
/// Renders a cached message body to PDF with headless Edge. Inline MIME images
/// are embedded as data URIs; remote image URLs and links are intentionally
/// preserved so a network-capable renderer can load them at analysis time.
/// This is only invoked from the AI analysis IPC path, never during sync.
/// </summary>
internal static class EmailPdfRenderer
{
    private const int MaxHtmlBytes = 32 * 1024 * 1024;
    private const int MaxStderrChars = 4096;
    private static readonly SemaphoreSlim RenderGate = new(1, 1);

    private static readonly string RenderRoot = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CoursePlannerMail",
        "render-tmp");

    private static readonly Regex CidPattern = new(@"cid:([^""'\s>)]+)", RegexOptions.IgnoreCase | RegexOptions.Compiled);
    private static readonly Regex PairedDangerousPattern = new(
        @"<(script|iframe|object|embed|form|svg|noscript)\b[^>]*>.*?</\1\s*>?",
        RegexOptions.IgnoreCase | RegexOptions.Singleline | RegexOptions.Compiled);
    private static readonly Regex UnpairedDangerousPattern = new(
        @"</?(script|iframe|object|embed|form|base|meta|link|svg)\b[^>]*>",
        RegexOptions.IgnoreCase | RegexOptions.Compiled);
    private static readonly Regex EventAttributePattern = new(
        @"[\s/]+on[a-z]+\s*=\s*(""[^""]*""|'[^']*'|[^\s>]+)",
        RegexOptions.IgnoreCase | RegexOptions.Compiled);
    private static readonly Regex DangerousUriPattern = new(
        @"\b(href|src|action|formaction)\s*=\s*(""\s*(?:javascript|vbscript):[^""]*""|'\s*(?:javascript|vbscript):[^']*'|(?:javascript|vbscript):[^\s>]+)",
        RegexOptions.IgnoreCase | RegexOptions.Compiled);

    private static readonly HashSet<string> AllowedImageTypes = new(StringComparer.OrdinalIgnoreCase)
    {
        "image/png",
        "image/jpeg",
        "image/jpg",
        "image/gif",
        "image/webp",
        "image/bmp",
        "image/x-icon",
        "image/avif",
    };

    public static void CleanupTempDirectory()
    {
        try
        {
            if (Directory.Exists(RenderRoot))
            {
                Directory.Delete(RenderRoot, recursive: true);
            }
        }
        catch
        {
            // Best-effort sweep of orphaned render folders.
        }
    }

    public static async Task<byte[]> RenderAsync(
        CachedEmail email,
        IReadOnlyList<CachedAttachment> attachments,
        CancellationToken cancellationToken = default)
    {
        var html = BuildHtml(email, attachments);
        if (Encoding.UTF8.GetByteCount(html) > MaxHtmlBytes)
            throw new MailServiceException("Email HTML is too large to render");

        var edge = FindEdge() ?? throw new MailServiceException(
            "Microsoft Edge is required to render the email as a PDF");

        await RenderGate.WaitAsync(cancellationToken);
        try
        {
            var first = await RunEdgeAttemptAsync(
                edge,
                html,
                headlessArg: "--headless=new",
                extraArgs: Array.Empty<string>(),
                cancellationToken);
            if (first.Pdf is not null)
                return first.Pdf;

            // Some Windows desktop environments exit the initial --headless=new
            // stub or fail Chromium sandboxing; retry once in classic headless
            // mode with --no-sandbox.
            var fallback = await RunEdgeAttemptAsync(
                edge,
                html,
                headlessArg: "--headless",
                extraArgs: new[] { "--no-sandbox" },
                cancellationToken);
            if (fallback.Pdf is not null)
                return fallback.Pdf;

            var detail = FormatFailureDetail(fallback.ExitCode, fallback.Stderr)
                ?? FormatFailureDetail(first.ExitCode, first.Stderr);
            throw new MailServiceException(
                string.IsNullOrEmpty(detail)
                    ? "Microsoft Edge did not produce an email PDF"
                    : $"Microsoft Edge did not produce an email PDF ({detail})");
        }
        finally
        {
            RenderGate.Release();
        }
    }

    private sealed record EdgeAttemptResult(byte[]? Pdf, int ExitCode, string Stderr);

    private static async Task<EdgeAttemptResult> RunEdgeAttemptAsync(
        string edge,
        string html,
        string headlessArg,
        string[] extraArgs,
        CancellationToken cancellationToken)
    {
        var work = Path.Combine(RenderRoot, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(work);
        var htmlPath = Path.Combine(work, "email.html");
        var pdfPath = Path.Combine(work, "email.pdf");
        var profileDir = Path.Combine(work, "profile");
        try
        {
            await File.WriteAllTextAsync(htmlPath, html, new UTF8Encoding(false), cancellationToken);
            var start = new ProcessStartInfo
            {
                FileName = edge,
                WorkingDirectory = work,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardInput = true,
                RedirectStandardError = true,
                RedirectStandardOutput = true,
            };

            // Prevent WebView2 or Chromium variables inherited from the Tauri
            // host process from interfering with standalone headless Edge.
            var keysToRemove = start.Environment.Keys
                .Where(k =>
                    k.StartsWith("WEBVIEW2_", StringComparison.OrdinalIgnoreCase) ||
                    k.StartsWith("CHROME_", StringComparison.OrdinalIgnoreCase) ||
                    k.StartsWith("MSEDGE_", StringComparison.OrdinalIgnoreCase) ||
                    k.StartsWith("EDGE_", StringComparison.OrdinalIgnoreCase))
                .ToList();
            foreach (var key in keysToRemove)
                start.Environment.Remove(key);

            start.ArgumentList.Add(headlessArg);
            start.ArgumentList.Add("--disable-gpu");
            start.ArgumentList.Add("--no-first-run");
            start.ArgumentList.Add("--no-default-browser-check");
            start.ArgumentList.Add("--disable-extensions");
            start.ArgumentList.Add("--disable-sync");
            start.ArgumentList.Add("--disable-crash-reporter");
            start.ArgumentList.Add("--disable-background-networking");
            start.ArgumentList.Add("--disable-background-mode");
            start.ArgumentList.Add("--no-service-autorun");
            start.ArgumentList.Add("--disable-features=msEdgeFirstRun,msEdgeStartupBoost,EdgeCollections,msEdgeSidebarV2,EdgeShoppingAssistant,OptimizationHints");
            start.ArgumentList.Add("--hide-scrollbars");
            start.ArgumentList.Add("--no-pdf-header-footer");
            foreach (var arg in extraArgs)
                start.ArgumentList.Add(arg);
            start.ArgumentList.Add($"--user-data-dir={profileDir}");
            start.ArgumentList.Add($"--print-to-pdf={pdfPath}");
            start.ArgumentList.Add(new Uri(htmlPath).AbsoluteUri);

            using var process = Process.Start(start)
                ?? throw new MailServiceException("Cannot start Microsoft Edge");
            try { process.StandardInput.Close(); } catch { }

            using var timeoutCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
            timeoutCts.CancelAfter(TimeSpan.FromSeconds(30));

            // Drain stdout/stderr concurrently; keep stderr bounded for diagnostics.
            var drainOut = DrainStreamAsync(process.StandardOutput, capture: false, timeoutCts.Token);
            var drainErr = DrainStreamAsync(process.StandardError, capture: true, timeoutCts.Token);
            try
            {
                await process.WaitForExitAsync(timeoutCts.Token);
                // Wait for child Edge processes inheriting stdout/stderr to finish
                // closing pipes and flushing email.pdf (bounded by the same 30s timeout).
                await Task.WhenAll(drainOut, drainErr).WaitAsync(timeoutCts.Token);
            }
            catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested)
            {
                TryKillProcessTree(process);
                throw new MailServiceException("Email PDF rendering timed out");
            }
            catch (OperationCanceledException)
            {
                TryKillProcessTree(process);
                throw;
            }

            // If an Edge launcher process exited while a detached child is still
            // writing the PDF, poll briefly before declaring failure.
            if (!File.Exists(pdfPath))
            {
                for (var waitStep = 0; waitStep < 20 && !File.Exists(pdfPath); waitStep++)
                {
                    await Task.Delay(150, timeoutCts.Token);
                }
            }

            var stderrText = drainErr.IsCompletedSuccessfully ? drainErr.Result : "";
            var exitCode = process.HasExited ? process.ExitCode : -1;

            if (!File.Exists(pdfPath))
                return new EdgeAttemptResult(null, exitCode, stderrText);

            var pdf = await ReadStablePdfAsync(pdfPath, timeoutCts.Token);
            if (pdf.Length < 5 || !pdf.AsSpan(0, 5).SequenceEqual("%PDF-"u8))
                return new EdgeAttemptResult(null, exitCode, stderrText);

            return new EdgeAttemptResult(pdf, exitCode, stderrText);
        }
        finally
        {
            // Delete plaintext email HTML and PDF immediately even if Edge still holds locks in profile/.
            TryDeleteFile(htmlPath);
            TryDeleteFile(pdfPath);
            for (var attempt = 0; attempt < 4; attempt++)
            {
                try
                {
                    if (Directory.Exists(work)) Directory.Delete(work, recursive: true);
                    break;
                }
                catch
                {
                    if (attempt < 3) await Task.Delay(150);
                }
            }
        }
    }

    private static async Task<byte[]> ReadStablePdfAsync(string pdfPath, CancellationToken token)
    {
        for (var attempt = 0; attempt < 5; attempt++)
        {
            try
            {
                var bytes = await File.ReadAllBytesAsync(pdfPath, token);
                if (bytes.Length >= 5)
                    return bytes;
            }
            catch (IOException) when (attempt < 4)
            {
                // Child process may still be closing the output handle.
            }
            await Task.Delay(100, token);
        }
        return await File.ReadAllBytesAsync(pdfPath, token);
    }

    private static async Task<string> DrainStreamAsync(StreamReader reader, bool capture, CancellationToken token)
    {
        var buffer = new char[4096];
        var sb = capture ? new StringBuilder() : null;
        try
        {
            int read;
            while ((read = await reader.ReadAsync(buffer.AsMemory(), token)) > 0)
            {
                if (sb is not null && sb.Length < MaxStderrChars)
                {
                    var take = Math.Min(read, MaxStderrChars - sb.Length);
                    sb.Append(buffer, 0, take);
                }
            }
        }
        catch
        {
            // Ignore stream teardown errors on process exit or timeout.
        }
        return sb?.ToString() ?? "";
    }

    private static string? FormatFailureDetail(int exitCode, string stderr)
    {
        var lines = stderr
            .Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries)
            .Select(l => l.Trim())
            .Where(l => !string.IsNullOrWhiteSpace(l) && !l.Contains("qqbrowser", StringComparison.OrdinalIgnoreCase))
            .TakeLast(2)
            .Select(l => l.Length > 180 ? l[..180] : l)
            .ToArray();
        if (lines.Length == 0)
            return exitCode == 0 ? null : $"exit {exitCode}";
        return $"exit {exitCode}: {string.Join(" | ", lines)}";
    }

    private static void TryKillProcessTree(Process process)
    {
        try { process.Kill(entireProcessTree: true); } catch { }
    }

    private static void TryDeleteFile(string path)
    {
        try { if (File.Exists(path)) File.Delete(path); } catch { }
    }

    internal static string BuildHtml(CachedEmail email, IReadOnlyList<CachedAttachment> attachments)
    {
        var images = attachments
            .Where(a => a.Data is { Length: > 0 } && AllowedImageTypes.Contains(a.ContentType))
            .ToList();
        var byCid = new Dictionary<string, CachedAttachment>(StringComparer.OrdinalIgnoreCase);
        foreach (var image in images)
        {
            var cid = NormalizeCid(image.ContentId);
            if (cid.Length > 0) byCid[cid] = image;
        }
        var used = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        var body = email.BodyHtml;
        if (string.IsNullOrWhiteSpace(body))
        {
            body = $"<pre>{WebUtility.HtmlEncode(email.BodyText ?? "")}</pre>";
        }
        else
        {
            body = SanitizeHtml(body);
            body = CidPattern.Replace(body, match =>
            {
                string raw;
                try { raw = Uri.UnescapeDataString(match.Groups[1].Value); }
                catch { raw = match.Groups[1].Value; }
                var cid = NormalizeCid(raw);
                if (!byCid.TryGetValue(cid, out var image) || image.Data is null) return match.Value;
                used.Add(cid);
                return DataUri(image);
            });
        }

        // Inline images that the HTML did not reference are still preserved.
        var unused = images
            .Where(image => image.Data is not null && !used.Contains(NormalizeCid(image.ContentId)))
            .Take(20)
            .ToList();
        if (unused.Count > 0)
        {
            var gallery = new StringBuilder("<section class=\"mail-images\"><h3>Inline images</h3>");
            foreach (var image in unused)
            {
                gallery.Append("<figure><img alt=\"")
                    .Append(WebUtility.HtmlEncode(image.Name))
                    .Append("\" src=\"")
                    .Append(DataUri(image))
                    .Append("\" /><figcaption>")
                    .Append(WebUtility.HtmlEncode(image.Name))
                    .Append("</figcaption></figure>");
            }
            gallery.Append("</section>");
            body += gallery.ToString();
        }

        var subject = WebUtility.HtmlEncode(email.Subject);
        var from = WebUtility.HtmlEncode(email.Sender);
        var received = WebUtility.HtmlEncode(email.ReceivedAt ?? "");
        return $$"""
            <!doctype html>
            <html><head><meta charset="utf-8">
            <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src https: http: data:; style-src 'unsafe-inline' https: http:; font-src https: http: data:;">
            <style>
              @page { size: A4; margin: 14mm; }
              body { margin: 0; color: #1b1b21; font: 13px/1.55 "Segoe UI", "Microsoft YaHei", sans-serif; }
              .mail-meta { padding-bottom: 10px; margin-bottom: 16px; border-bottom: 1px solid #c7c5d0; }
              .mail-meta h1 { margin: 0 0 4px; font-size: 18px; }
              .mail-meta p { margin: 0; color: #55545e; font-size: 11px; }
              img { max-width: 100%; height: auto; }
              a { color: #4f46e5; }
              pre { white-space: pre-wrap; overflow-wrap: anywhere; font: inherit; }
              .mail-images { margin-top: 18px; padding-top: 10px; border-top: 1px solid #c7c5d0; }
              .mail-images figure { margin: 10px 0; }
              .mail-images figcaption { color: #55545e; font-size: 10px; }
            </style></head>
            <body>
              <header class="mail-meta">
                <h1>{{subject}}</h1>
                <p>From: {{from}}</p>
                <p>{{received}}</p>
              </header>
              <main>{{body}}</main>
            </body></html>
            """;
    }

    internal static string SanitizeHtml(string html)
    {
        var sanitized = PairedDangerousPattern.Replace(html, "");
        sanitized = UnpairedDangerousPattern.Replace(sanitized, "");
        sanitized = EventAttributePattern.Replace(sanitized, "");
        sanitized = DangerousUriPattern.Replace(sanitized, "$1=\"#\"");
        return sanitized;
    }

    private static string DataUri(CachedAttachment attachment)
    {
        var type = AllowedImageTypes.Contains(attachment.ContentType)
            ? attachment.ContentType
            : "image/png";
        return $"data:{type};base64,{Convert.ToBase64String(attachment.Data ?? Array.Empty<byte>())}";
    }

    private static string NormalizeCid(string? cid)
    {
        if (string.IsNullOrWhiteSpace(cid)) return "";
        return cid.Trim().Trim('<', '>').Trim();
    }

    private static string? FindEdge()
    {
        var candidates = new[]
        {
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), "Microsoft", "Edge", "Application", "msedge.exe"),
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "Microsoft", "Edge", "Application", "msedge.exe"),
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Microsoft", "Edge", "Application", "msedge.exe"),
        };
        foreach (var candidate in candidates)
            if (File.Exists(candidate)) return candidate;
        var path = Environment.GetEnvironmentVariable("PATH") ?? "";
        foreach (var directory in path.Split(Path.PathSeparator))
        {
            if (string.IsNullOrWhiteSpace(directory)) continue;
            var candidate = Path.Combine(directory.Trim(), "msedge.exe");
            if (File.Exists(candidate)) return candidate;
        }
        return null;
    }
}
