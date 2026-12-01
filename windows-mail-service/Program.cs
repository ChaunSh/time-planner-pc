using System.Collections.Concurrent;
using System.IO.Pipes;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

[assembly: System.Runtime.Versioning.SupportedOSPlatform("windows")]

namespace CoursePlanner.MailService;

internal static class Program
{
    private const int ProtocolVersion = 1;
    private const string ServiceVersion = "0.2.0";
    private const int MaxRequestChars = 1_048_576;
    private const int MaxConcurrentClients = 32;
    private const int PipeBufferBytes = 64 * 1024;

    private static readonly Regex ValidPipeNamePattern = new(@"^[A-Za-z0-9._-]{1,128}$", RegexOptions.Compiled);
    private static readonly HashSet<string> ReservedDeviceNames = new(StringComparer.OrdinalIgnoreCase)
    {
        "CON", "PRN", "AUX", "NUL",
        "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    };

    private static readonly string SettingsDirectory = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CoursePlannerMail");
    private static readonly SettingsStore Settings = new(SettingsDirectory);
    private static readonly EmailStore Store = new(Path.Combine(SettingsDirectory, "mail.db"));
    private static readonly AuthService Auth = new(Settings);
    private static readonly ImapSyncService Sync = new(Store, Settings, Auth);

    private static string _pipeName = "courseplanner-mail-v1";
    private static CancellationTokenSource? _backgroundCts;

    private static async Task<int> Main(string[] args)
    {
        // MailKit needs legacy code pages for GBK/GB2312/Big5 subjects and bodies.
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        var pipeName = "courseplanner-mail-v1";
        for (var index = 0; index < args.Length - 1; index++)
        {
            if (args[index] == "--pipe")
            {
                pipeName = args[index + 1];
            }
        }
        if (!ValidPipeNamePattern.IsMatch(pipeName))
        {
            Console.Error.WriteLine("Invalid --pipe argument");
            return 2;
        }

        // A named kernel object survives for the lifetime of this process and
        // prevents two app instances from starting separate workers for one pipe.
        var identity = WindowsIdentity.GetCurrent().User?.Value ?? Environment.UserName;
        var key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(identity + "\n" + pipeName)));
        using var instance = new Mutex(false, "Local\\CoursePlannerMail-" + key, out var created);
        if (!created) return 0;

        Directory.CreateDirectory(SettingsDirectory);
        Store.Initialize();
        Store.RepairSubjects();
        EmailPdfRenderer.CleanupTempDirectory();

        _backgroundCts = new CancellationTokenSource();
        var backgroundTask = Sync.BackgroundLoopAsync(_backgroundCts.Token);
        _pipeName = pipeName;
        Console.Error.WriteLine($"Course Planner mail service v{ServiceVersion} listening on {pipeName}");

        using var shutdown = new CancellationTokenSource();
        using var clientSlots = new SemaphoreSlim(MaxConcurrentClients, MaxConcurrentClients);
        var clients = new ConcurrentDictionary<int, Task>();
        var clientNumber = 0;
        try
        {
            while (!shutdown.IsCancellationRequested)
            {
                await clientSlots.WaitAsync(shutdown.Token);
                NamedPipeServerStream server;
                try
                {
                    server = new NamedPipeServerStream(
                        pipeName,
                        PipeDirection.InOut,
                        MaxConcurrentClients,
                        PipeTransmissionMode.Byte,
                        PipeOptions.Asynchronous | PipeOptions.CurrentUserOnly,
                        PipeBufferBytes,
                        PipeBufferBytes);
                }
                catch
                {
                    clientSlots.Release();
                    throw;
                }

                try
                {
                    await server.WaitForConnectionAsync(shutdown.Token);
                }
                catch
                {
                    server.Dispose();
                    clientSlots.Release();
                    throw;
                }

                var id = Interlocked.Increment(ref clientNumber);
                var task = Task.Run(async () =>
                {
                    try
                    {
                        using (server)
                        {
                            try
                            {
                                if (await HandleClientAsync(server, _backgroundCts.Token))
                                {
                                    _backgroundCts.Cancel();
                                    shutdown.Cancel();
                                }
                            }
                            catch (IOException) { }
                            catch (OperationCanceledException) { }
                        }
                    }
                    finally
                    {
                        clients.TryRemove(id, out _);
                        clientSlots.Release();
                    }
                });
                clients[id] = task;
            }
        }
        catch (OperationCanceledException) when (shutdown.IsCancellationRequested) { }

        _backgroundCts.Cancel();
        await Task.WhenAll(clients.Values);
        await backgroundTask;
        await Auth.CancelPendingAuthAsync();
        _backgroundCts.Dispose();
        Console.Error.WriteLine("Course Planner mail service stopped");
        return 0;
    }

    private static async Task<string?> ReadBoundedLineAsync(StreamReader reader, int maxChars, CancellationToken cancellationToken)
    {
        var buffer = new char[4096];
        var builder = new StringBuilder(256);
        while (true)
        {
            var read = await reader.ReadAsync(buffer.AsMemory(), cancellationToken);
            if (read == 0) break;
            var newlineIndex = Array.IndexOf(buffer, '\n', 0, read);
            var take = newlineIndex >= 0 ? newlineIndex : read;
            if (builder.Length + take > maxChars)
            {
                return null;
            }
            builder.Append(buffer, 0, take);
            if (newlineIndex >= 0) break;
        }
        if (builder.Length > 0 && builder[^1] == '\r')
        {
            builder.Length--;
        }
        return builder.Length == 0 ? null : builder.ToString();
    }

    private static async Task<bool> HandleClientAsync(Stream stream, CancellationToken cancellationToken)
    {
        using var reader = new StreamReader(stream, Encoding.UTF8, false, 4096, leaveOpen: true);
        using var writer = new StreamWriter(stream, new UTF8Encoding(false), 4096, leaveOpen: true)
        {
            AutoFlush = true,
        };
        var line = await ReadBoundedLineAsync(reader, MaxRequestChars, cancellationToken);
        if (line is null)
        {
            await WriteErrorAsync(writer, null, "Request is missing or too large");
            return false;
        }

        string? id = null;
        try
        {
            using var document = JsonDocument.Parse(line);
            var root = document.RootElement;
            if (root.ValueKind != JsonValueKind.Object)
            {
                await WriteErrorAsync(writer, null, "IPC request must be a JSON object");
                return false;
            }
            id = root.TryGetProperty("id", out var idValue) && idValue.ValueKind == JsonValueKind.String
                ? idValue.GetString()
                : null;
            var method = root.TryGetProperty("method", out var methodValue) && methodValue.ValueKind == JsonValueKind.String
                ? methodValue.GetString()
                : null;
            if (string.IsNullOrWhiteSpace(method))
            {
                await WriteErrorAsync(writer, id, "IPC method is required");
                return false;
            }
            var parameters = root.TryGetProperty("params", out var paramsValue)
                ? paramsValue.Clone()
                : default;

            var (shouldStop, result) = await DispatchAsync(method, parameters, cancellationToken);
            await WriteSuccessAsync(writer, id, result);
            return shouldStop;
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (JsonException)
        {
            await WriteErrorAsync(writer, id, "Invalid JSON request");
            return false;
        }
        catch (ArgumentException exception)
        {
            await WriteErrorAsync(writer, id, exception.Message);
            return false;
        }
        catch (MailServiceException exception)
        {
            await WriteErrorAsync(writer, id, exception.Message);
            return false;
        }
        catch (Exception)
        {
            await WriteErrorAsync(writer, id, "Mail service request failed");
            return false;
        }
    }

    private static async Task<(bool ShouldStop, JsonNode? Result)> DispatchAsync(
        string method,
        JsonElement parameters,
        CancellationToken cancellationToken)
    {
        switch (method)
        {
            case "health":
                return (false, new JsonObject
                {
                    ["status"] = "ok",
                    ["protocolVersion"] = ProtocolVersion,
                    ["serviceVersion"] = ServiceVersion,
                    ["pipeName"] = _pipeName,
                });
            case "get_config":
                return (false, JsonSerializer.SerializeToNode(Settings.Load(), SettingsStore.JsonOptions));
            case "set_config":
                return (false, SetConfig(parameters));
            case "auth_status":
                return (false, await Auth.GetAuthStatusAsync(Sync.GetStatusSnapshot()));
            case "start_auth":
                return (false, await Auth.StartAuthAsync(cancellationToken));
            case "sign_out":
                return (false, await Auth.SignOutAsync(
                    op => Sync.RunUnderSyncGateAsync(op, cancellationToken),
                    cancellationToken));
            case "sync_now":
                return (false, await Sync.SyncNowAsync(cancellationToken));
            case "get_retention":
            {
                var retention = Settings.Load();
                return (false, new JsonObject
                {
                    ["emailRetentionDays"] = retention.EmailRetentionDays,
                    ["rawAiRetentionDays"] = retention.RawAiRetentionDays,
                    ["automaticCleanup"] = retention.AutomaticCleanup,
                    ["lastCleanupAt"] = Store.GetMeta("last_cleanup_at"),
                    ["nextCleanupAt"] = NextCleanupAt(retention),
                });
            }
            case "set_retention":
                return (false, SetRetention(parameters));
            case "get_sync_status":
                return (false, Sync.GetSyncStatus());
            case "set_sync_interval":
                return (false, Sync.SetSyncInterval(ReadInt(parameters, "intervalMinutes", Settings.Load().SyncIntervalMinutes)));
            case "cleanup":
                return (false, await Sync.CleanupAsync(Settings.Load(), cancellationToken));
            case "clear_cache":
                return (false, await Sync.ClearCacheAsync(cancellationToken));
            case "cache_stats":
            {
                var cacheSettings = Settings.Load();
                return (false, new JsonObject
                {
                    ["cachedEmails"] = Store.Count(),
                    ["lastSyncAt"] = Store.GetMeta("last_sync_at"),
                    ["lastCleanupAt"] = Store.GetMeta("last_cleanup_at"),
                    ["nextCleanupAt"] = NextCleanupAt(cacheSettings),
                });
            }
            case "list_cached_emails":
                return (false, await ListCachedEmailsAsync(parameters));
            case "read_cached_email":
                return (false, await ReadCachedEmailAsync(parameters));
            case "render_email_pdf":
                return (false, await RenderEmailPdfAsync(parameters, cancellationToken));
            case "list_cached_attachments":
                return (false, await ListCachedAttachmentsAsync(parameters));
            case "read_cached_pdf_attachment":
                return (false, await ReadCachedPdfAttachmentAsync(parameters));
            case "shutdown":
                return (true, new JsonObject { ["stopped"] = true });
            default:
                throw new ArgumentException($"Unknown IPC method: {method}");
        }
    }

    private static JsonNode SetConfig(JsonElement parameters)
    {
        var updated = Settings.Update(settings =>
        {
            var clientId = ReadString(parameters, "clientId", settings.ClientId);
            var tenant = ReadString(parameters, "tenant", settings.Tenant);
            var redirectUri = ReadString(parameters, "redirectUri", settings.RedirectUri);
            SettingsStore.ValidateAuthConfig(clientId, tenant, redirectUri);
            settings.ClientId = clientId.Trim();
            settings.Tenant = tenant.Trim();
            settings.RedirectUri = redirectUri.Trim();
        });
        Auth.InvalidateClient();
        return JsonSerializer.SerializeToNode(updated, SettingsStore.JsonOptions)!;
    }

    private static JsonNode SetRetention(JsonElement parameters)
    {
        var updated = Settings.Update(settings =>
        {
            var emailDays = ReadInt(parameters, "emailRetentionDays", settings.EmailRetentionDays);
            var rawAiDays = ReadInt(parameters, "rawAiRetentionDays", settings.RawAiRetentionDays);
            if (emailDays is < 1 or > 3650 || rawAiDays is < 1 or > 3650)
            {
                throw new ArgumentException("Retention days must be between 1 and 3650");
            }
            settings.EmailRetentionDays = emailDays;
            settings.RawAiRetentionDays = rawAiDays;
            settings.AutomaticCleanup = ReadBool(parameters, "automaticCleanup", settings.AutomaticCleanup);
        });
        return new JsonObject
        {
            ["emailRetentionDays"] = updated.EmailRetentionDays,
            ["rawAiRetentionDays"] = updated.RawAiRetentionDays,
            ["automaticCleanup"] = updated.AutomaticCleanup,
            ["lastCleanupAt"] = Store.GetMeta("last_cleanup_at"),
            ["nextCleanupAt"] = NextCleanupAt(updated),
        };
    }

    // The service checks cleanup at most once every 24 hours while running.
    private static string? NextCleanupAt(MailSettings settings)
    {
        if (!settings.AutomaticCleanup) return null;
        var last = Store.GetMeta("last_cleanup_at");
        if (DateTimeOffset.TryParse(last, null,
                System.Globalization.DateTimeStyles.RoundtripKind, out var parsed))
        {
            return parsed.AddHours(24).ToString("o");
        }
        return DateTimeOffset.UtcNow.ToString("o");
    }

    private static async Task<JsonNode> ListCachedEmailsAsync(JsonElement parameters)
    {
        var limit = Math.Clamp(ReadInt(parameters, "limit", 20), 1, 100);
        var account = await Auth.CurrentAccountIdAsync();
        var emails = new JsonArray();
        foreach (var email in Store.ListCachedSummaries(account, limit))
        {
            emails.Add(new JsonObject
            {
                ["uid"] = email.CacheId,
                ["folder"] = email.Folder,
                ["subject"] = email.Subject,
                ["from"] = email.Sender,
                ["receivedAt"] = email.ReceivedAt,
                ["hasBody"] = email.HasBody,
                ["fetchStatus"] = email.FetchStatus,
            });
        }
        return new JsonObject { ["emails"] = emails };
    }

    private static async Task<JsonNode> ReadCachedEmailAsync(JsonElement parameters)
    {
        var uid = ReadString(parameters, "uid", "");
        if (string.IsNullOrWhiteSpace(uid))
        {
            throw new ArgumentException("Cached email UID is required");
        }
        var email = Store.GetCached(await Auth.CurrentAccountIdAsync(), uid)
            ?? throw new MailServiceException("Cached email was not found");
        if (string.IsNullOrWhiteSpace(email.BodyText))
        {
            throw new MailServiceException("Cached email has no body text; sync again");
        }
        return new JsonObject
        {
            ["uid"] = email.CacheId,
            ["folder"] = email.Folder,
            ["subject"] = email.Subject,
            ["from"] = email.Sender,
            ["receivedAt"] = email.ReceivedAt,
            ["text"] = email.BodyText.Length > 100_000
                ? email.BodyText[..100_000]
                : email.BodyText,
        };
    }

    private static async Task<JsonNode> RenderEmailPdfAsync(JsonElement parameters, CancellationToken cancellationToken)
    {
        var uid = ReadString(parameters, "uid", "");
        if (string.IsNullOrWhiteSpace(uid))
            throw new ArgumentException("Cached email UID is required");
        var account = await Auth.CurrentAccountIdAsync();
        var email = Store.GetCached(account, uid)
            ?? throw new MailServiceException("Cached email was not found");
        if (string.IsNullOrWhiteSpace(email.BodyText) && string.IsNullOrWhiteSpace(email.BodyHtml))
            throw new MailServiceException("Cached email has no body; sync again");
        var images = Store.ReadCachedImages(account, uid);
        var pdf = await EmailPdfRenderer.RenderAsync(email, images, cancellationToken);
        if (pdf.Length is < 5 or > 10 * 1024 * 1024)
            throw new MailServiceException("Rendered email PDF is empty or larger than 10 MiB");
        if (!pdf.AsSpan(0, 5).SequenceEqual("%PDF-"u8))
            throw new MailServiceException("Rendered email PDF is invalid");
        return new JsonObject
        {
            ["pdfBase64"] = Convert.ToBase64String(pdf),
            ["fileName"] = $"{SanitizeFileName(email.Subject)}.pdf",
        };
    }

    private static string SanitizeFileName(string value)
    {
        var cleaned = new string(value
            .Take(80)
            .Select(c => char.IsControl(c) || c is '/' or '\\' or ':' or '*' or '?' or '"' or '<' or '>' or '|'
                ? '_'
                : c)
            .ToArray()).Trim().TrimEnd('.');
        if (string.IsNullOrWhiteSpace(cleaned) || ReservedDeviceNames.Contains(cleaned))
        {
            return "email";
        }
        return cleaned;
    }

    private static async Task<JsonNode> ListCachedAttachmentsAsync(JsonElement parameters)
    {
        var emailId = ReadString(parameters, "uid", "");
        if (string.IsNullOrWhiteSpace(emailId)) throw new ArgumentException("Cached mail ID is required");
        var account = await Auth.CurrentAccountIdAsync();
        if (Store.GetCached(account, emailId) is null) throw new MailServiceException("Cached mail was not found");
        var list = new JsonArray();
        foreach (var attachment in Store.ListAttachments(account, emailId))
        {
            list.Add(new JsonObject
            {
                ["id"] = attachment.Id,
                ["name"] = attachment.Name,
                ["contentType"] = attachment.ContentType,
                ["status"] = attachment.Status,
                ["cachedBytes"] = attachment.Size,
            });
        }
        return new JsonObject { ["attachments"] = list };
    }

    private static async Task<JsonNode> ReadCachedPdfAttachmentAsync(JsonElement parameters)
    {
        var emailId = ReadString(parameters, "uid", "");
        var attachmentId = ReadString(parameters, "attachmentId", "");
        if (string.IsNullOrWhiteSpace(emailId) || string.IsNullOrWhiteSpace(attachmentId))
            throw new ArgumentException("Cached mail and attachment IDs are required");
        var data = Store.ReadPdfAttachment(await Auth.CurrentAccountIdAsync(), emailId, attachmentId)
            ?? throw new MailServiceException("Cached PDF attachment is unavailable");
        return new JsonObject { ["pdfBase64"] = Convert.ToBase64String(data) };
    }

    private static string ReadString(JsonElement parameters, string name, string fallback) =>
        parameters.ValueKind == JsonValueKind.Object
            && parameters.TryGetProperty(name, out var value)
            && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? fallback
            : fallback;

    private static int ReadInt(JsonElement parameters, string name, int fallback) =>
        parameters.ValueKind == JsonValueKind.Object
            && parameters.TryGetProperty(name, out var value)
            && value.TryGetInt32(out var result)
            ? result
            : fallback;

    private static bool ReadBool(JsonElement parameters, string name, bool fallback) =>
        parameters.ValueKind == JsonValueKind.Object
            && parameters.TryGetProperty(name, out var value)
            && (value.ValueKind == JsonValueKind.True || value.ValueKind == JsonValueKind.False)
            ? value.GetBoolean()
            : fallback;

    private static async Task WriteSuccessAsync(StreamWriter writer, string? id, JsonNode? result)
    {
        var response = new JsonObject
        {
            ["id"] = id,
            ["ok"] = true,
            ["result"] = result,
        };
        await writer.WriteLineAsync(response.ToJsonString(SettingsStore.JsonOptions));
    }

    private static async Task WriteErrorAsync(StreamWriter writer, string? id, string error)
    {
        var response = new JsonObject
        {
            ["id"] = id,
            ["ok"] = false,
            ["error"] = error,
        };
        await writer.WriteLineAsync(response.ToJsonString(SettingsStore.JsonOptions));
    }
}
