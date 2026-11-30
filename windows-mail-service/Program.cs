using System.IO.Pipes;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using MailKit;
using MailKit.Net.Imap;
using MailKit.Security;
using MailKit.Search;
using Microsoft.Identity.Client;
using MimeKit;
using MimeKit.Utils;

[assembly: System.Runtime.Versioning.SupportedOSPlatform("windows")]

namespace CoursePlanner.MailService;

internal sealed class MailSettings
{
    public string ClientId { get; set; } = "";
    public string Tenant { get; set; } = "";
    public string RedirectUri { get; set; } = "http://localhost:53682/";
    public int EmailRetentionDays { get; set; } = 30;
    public int RawAiRetentionDays { get; set; } = 30;
    public bool AutomaticCleanup { get; set; } = true;
    public int SyncIntervalMinutes { get; set; } = 15;
}

internal static class Program
{
    private const int ProtocolVersion = 1;
    private const string ServiceVersion = "0.2.0";
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = false,
    };
    private static readonly string SettingsDirectory = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CoursePlannerMail");
    private static readonly string SettingsPath = Path.Combine(SettingsDirectory, "settings.json");
    private static readonly EmailStore Store = new(Path.Combine(SettingsDirectory, "mail.db"));
    private static string PipeName = "courseplanner-mail-v1";
    private static readonly string[] MailScopes =
    {
        "https://outlook.office.com/IMAP.AccessAsUser.All",
        "offline_access",
    };
    private static readonly object AuthSync = new();
    private static readonly object SettingsSync = new();
    private static readonly SemaphoreSlim AuthOperationGate = new(1, 1);
    private static CancellationTokenSource? AuthCts;
    private static Task? AuthTask;
    private static readonly SemaphoreSlim SyncGate = new(1, 1);
    private static CancellationTokenSource? BackgroundCts;
    private static DateTimeOffset? NextSyncAt;
    private static bool SyncInProgress;
    private static bool AuthInProgress;
    private static string? PendingUserCode;
    private static string? PendingVerificationUrl;
    private static string? PendingMessage;
    private static string? PendingAuthError;
    private static DateTimeOffset? PendingExpiresAt;
    private static string? SignedInAccount;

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

        // A named kernel object survives for the lifetime of this process and
        // prevents two app instances from starting separate workers for one pipe.
        var identity = System.Security.Principal.WindowsIdentity.GetCurrent().User?.Value ?? Environment.UserName;
        var key = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(Encoding.UTF8.GetBytes(identity + "\n" + pipeName)));
        using var instance = new Mutex(false, "Local\\CoursePlannerMail-" + key, out var created);
        if (!created) return 0;
        Directory.CreateDirectory(SettingsDirectory);
        Store.Initialize();
        Store.RepairSubjects();
        BackgroundCts = new CancellationTokenSource();
        var backgroundTask = BackgroundLoopAsync(BackgroundCts.Token);
        PipeName = pipeName;
        Console.Error.WriteLine($"Course Planner mail service v{ServiceVersion} listening on {pipeName}");
        using var shutdown = new CancellationTokenSource();
        var clients = new System.Collections.Concurrent.ConcurrentDictionary<int, Task>();
        var clientNumber = 0;
        try
        {
            while (!shutdown.IsCancellationRequested)
            {
                var server = new NamedPipeServerStream(pipeName, PipeDirection.InOut,
                    NamedPipeServerStream.MaxAllowedServerInstances, PipeTransmissionMode.Byte,
                    PipeOptions.Asynchronous | PipeOptions.CurrentUserOnly, 1 << 20, 1 << 20);
                try { await server.WaitForConnectionAsync(shutdown.Token); }
                catch { server.Dispose(); throw; }
                var id = Interlocked.Increment(ref clientNumber);
                var task = Task.Run(async () =>
                {
                    using (server)
                    {
                        try
                        {
                            if (await HandleClientAsync(server, BackgroundCts.Token)) { BackgroundCts.Cancel(); shutdown.Cancel(); }
                        }
                        catch (IOException) { }
                        catch (OperationCanceledException) { }
                    }
                });
                clients[id] = task;
                _ = task.ContinueWith(_ => clients.TryRemove(id, out var ignored));
            }
        }
        catch (OperationCanceledException) when (shutdown.IsCancellationRequested) { }
        BackgroundCts.Cancel();
        await Task.WhenAll(clients.Values);
        await backgroundTask;
        Task? authTask;
        lock (AuthSync) { AuthCts?.Cancel(); authTask = AuthTask; }
        if (authTask is not null) await authTask;
        BackgroundCts.Dispose();
        Console.Error.WriteLine("Course Planner mail service stopped");
        return 0;
    }

    private static async Task<bool> HandleClientAsync(Stream stream, CancellationToken cancellationToken)
    {
        using var reader = new StreamReader(stream, Encoding.UTF8, false, 4096, leaveOpen: true);
        using var writer = new StreamWriter(stream, new UTF8Encoding(false), 4096, leaveOpen: true)
        {
            AutoFlush = true,
        };
        var request = new StringBuilder();
        var character = new char[1];
        while (request.Length <= 1_048_576)
        {
            var read = await reader.ReadAsync(character.AsMemory(), cancellationToken);
            if (read == 0 || character[0] == '\n') break;
            request.Append(character[0]);
        }
        var line = request.ToString();
        if (line.Length == 0 || line.Length > 1_048_576)
        {
            await WriteErrorAsync(writer, null, "Request is missing or too large");
            return false;
        }

        string? id = null;
        try
        {
            using var document = JsonDocument.Parse(line);
            var root = document.RootElement;
            id = root.TryGetProperty("id", out var idValue) ? idValue.GetString() : null;
            var method = root.TryGetProperty("method", out var methodValue)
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

            JsonNode? result;
            switch (method)
            {
                case "health":
                    result = new JsonObject
                    {
                        ["status"] = "ok",
                        ["protocolVersion"] = ProtocolVersion,
                        ["serviceVersion"] = ServiceVersion,
                        ["pipeName"] = PipeName,
                    };
                    break;
                case "get_config":
                    result = JsonSerializer.SerializeToNode(LoadSettings(), JsonOptions);
                    break;
                case "set_config":
                    result = SetConfig(parameters);
                    break;
                case "auth_status":
                    result = await AuthStatusAsync();
                    break;
                case "start_auth":
                    result = await StartAuthAsync();
                    break;
                case "sign_out":
                    result = await SignOutAsync();
                    break;
                case "sync_now":
                    result = await SyncNowAsync(cancellationToken);
                    break;
                case "get_retention":
                    var retention = LoadSettings();
                    result = new JsonObject
                    {
                        ["emailRetentionDays"] = retention.EmailRetentionDays,
                        ["rawAiRetentionDays"] = retention.RawAiRetentionDays,
                        ["automaticCleanup"] = retention.AutomaticCleanup,
                        ["lastCleanupAt"] = Store.GetMeta("last_cleanup_at"),
                        ["nextCleanupAt"] = NextCleanupAt(retention),
                    };
                    break;
                case "set_retention":
                    result = SetRetention(parameters);
                    break;
                case "get_sync_status":
                    result = SyncStatus();
                    break;
                case "set_sync_interval":
                    result = SetSyncInterval(parameters);
                    break;
                case "cleanup":
                    var cleanupSettings = LoadSettings();
                    result = await CleanupAsync(cleanupSettings, cancellationToken);
                    break;
                case "clear_cache":
                    await SyncGate.WaitAsync(cancellationToken);
                    try {
                        var attachmentsBefore = Store.CountAttachments();
                        result = new JsonObject { ["deletedEmails"] = Store.ClearAll(), ["deletedAttachments"] = attachmentsBefore };
                    }
                    finally { SyncGate.Release(); }
                    break;
                case "cache_stats":
                    var cacheSettings = LoadSettings();
                    result = new JsonObject
                    {
                        ["cachedEmails"] = Store.Count(),
                        ["lastSyncAt"] = Store.GetMeta("last_sync_at"),
                        ["lastCleanupAt"] = Store.GetMeta("last_cleanup_at"),
                        ["nextCleanupAt"] = NextCleanupAt(cacheSettings),
                    };
                    break;
                case "list_cached_emails":
                    result = await ListCachedEmails(parameters);
                    break;
                case "read_cached_email":
                    result = await ReadCachedEmail(parameters);
                    break;
                case "list_cached_attachments":
                    result = await ListCachedAttachments(parameters);
                    break;
                case "read_cached_pdf_attachment":
                    result = await ReadCachedPdfAttachment(parameters);
                    break;
                case "shutdown":
                    await WriteSuccessAsync(writer, id, new JsonObject { ["stopped"] = true });
                    return true;
                default:
                    await WriteErrorAsync(writer, id, $"Unknown IPC method: {method}");
                    return false;
            }
            await WriteSuccessAsync(writer, id, result);
            return false;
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
        catch (InvalidOperationException exception)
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

    private static JsonNode SetConfig(JsonElement parameters)
    {
        lock (SettingsSync)
        {
        var settings = LoadSettings();
        var clientId = ReadString(parameters, "clientId", settings.ClientId);
        var tenant = ReadString(parameters, "tenant", settings.Tenant);
        var redirectUri = ReadString(parameters, "redirectUri", settings.RedirectUri);
        if (string.IsNullOrWhiteSpace(clientId) || string.IsNullOrWhiteSpace(tenant))
        {
            throw new ArgumentException("Client ID and tenant are required");
        }
        if (!Uri.TryCreate(redirectUri, UriKind.Absolute, out var redirect)
            || (redirect.Scheme != "http" && redirect.Scheme != "https"))
        {
            throw new ArgumentException("Redirect URI must be an absolute http(s) URI");
        }
        settings.ClientId = clientId.Trim();
        settings.Tenant = tenant.Trim();
        settings.RedirectUri = redirectUri.Trim();
        SaveSettings(settings);
        return JsonSerializer.SerializeToNode(settings, JsonOptions)!;

        }
    }

    private static async Task<string> CurrentAccountIdAsync()
    {
        var settings = LoadSettings();
        if (string.IsNullOrWhiteSpace(settings.ClientId) || string.IsNullOrWhiteSpace(settings.Tenant))
            throw new InvalidOperationException("Sign in to Microsoft 365 first");
        var account = (await BuildMsalApp(settings).GetAccountsAsync()).FirstOrDefault()
            ?? throw new InvalidOperationException("Sign in to Microsoft 365 first");
        return account.HomeAccountId.Identifier.ToLowerInvariant();
    }

    private static async Task<JsonNode> ListCachedEmails(JsonElement parameters)
    {
        var limit = Math.Clamp(ReadInt(parameters, "limit", 20), 1, 100);
        var emails = new JsonArray();
        var account = await CurrentAccountIdAsync();
        foreach (var email in Store.ListCached(account, limit))
        {
            emails.Add(new JsonObject
            {
                ["uid"] = email.CacheId,
                ["folder"] = email.Folder,
                ["subject"] = email.Subject,
                ["from"] = email.Sender,
                ["receivedAt"] = email.ReceivedAt,
                ["hasBody"] = !string.IsNullOrWhiteSpace(email.BodyText),
                ["fetchStatus"] = email.FetchStatus,
            });
        }
        return new JsonObject { ["emails"] = emails };
    }

    private static async Task<JsonNode> ReadCachedEmail(JsonElement parameters)
    {
        var uid = ReadString(parameters, "uid", "");
        if (string.IsNullOrWhiteSpace(uid))
        {
            throw new ArgumentException("Cached email UID is required");
        }
        var email = Store.GetCached(await CurrentAccountIdAsync(), uid)
            ?? throw new InvalidOperationException("Cached email was not found");
        if (string.IsNullOrWhiteSpace(email.BodyText))
        {
            throw new InvalidOperationException("Cached email has no body text; sync again");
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

    private static async Task<JsonNode> ListCachedAttachments(JsonElement parameters)
    {
        var emailId = ReadString(parameters, "uid", "");
        if (string.IsNullOrWhiteSpace(emailId)) throw new ArgumentException("Cached mail ID is required");
        var account = await CurrentAccountIdAsync();
        if (Store.GetCached(account, emailId) is null) throw new InvalidOperationException("Cached mail was not found");
        var list = new JsonArray();
        foreach (var attachment in Store.ListAttachments(account, emailId))
        {
            list.Add(new JsonObject { ["id"] = attachment.Id, ["name"] = attachment.Name,
                ["contentType"] = attachment.ContentType, ["status"] = attachment.Status, ["cachedBytes"] = attachment.Size });
        }
        return new JsonObject { ["attachments"] = list };
    }

    private static async Task<JsonNode> ReadCachedPdfAttachment(JsonElement parameters)
    {
        var emailId = ReadString(parameters, "uid", "");
        var attachmentId = ReadString(parameters, "attachmentId", "");
        if (string.IsNullOrWhiteSpace(emailId) || string.IsNullOrWhiteSpace(attachmentId))
            throw new ArgumentException("Cached mail and attachment IDs are required");
        var data = Store.ReadPdfAttachment(await CurrentAccountIdAsync(), emailId, attachmentId)
            ?? throw new InvalidOperationException("Cached PDF attachment is unavailable");
        return new JsonObject { ["pdfBase64"] = Convert.ToBase64String(data) };
    }

    private static JsonNode SetRetention(JsonElement parameters)
    {
        lock (SettingsSync)
        {
        var settings = LoadSettings();
        settings.EmailRetentionDays = ReadInt(parameters, "emailRetentionDays", settings.EmailRetentionDays);
        settings.RawAiRetentionDays = ReadInt(parameters, "rawAiRetentionDays", settings.RawAiRetentionDays);
        settings.AutomaticCleanup = ReadBool(parameters, "automaticCleanup", settings.AutomaticCleanup);
        if (settings.EmailRetentionDays is < 1 or > 3650
            || settings.RawAiRetentionDays is < 1 or > 3650)
        {
            throw new ArgumentException("Retention days must be between 1 and 3650");
        }
        SaveSettings(settings);
        return new JsonObject
        {
            ["emailRetentionDays"] = settings.EmailRetentionDays,
            ["rawAiRetentionDays"] = settings.RawAiRetentionDays,
            ["automaticCleanup"] = settings.AutomaticCleanup,
            ["lastCleanupAt"] = Store.GetMeta("last_cleanup_at"),
            ["nextCleanupAt"] = NextCleanupAt(settings),
        };

        }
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

    private static IPublicClientApplication BuildMsalApp(MailSettings settings)
    {
        var authority = $"https://login.microsoftonline.com/{settings.Tenant.Trim()}";
        var app = PublicClientApplicationBuilder
            .Create(settings.ClientId.Trim())
            .WithAuthority(authority)
            .WithRedirectUri(settings.RedirectUri.Trim())
            .Build();
        TokenCacheHelper.EnablePersistence(app.UserTokenCache);
        return app;
    }

    private static async Task<JsonNode> AuthStatusAsync()
    {
        var settings = LoadSettings();
        var configured = !string.IsNullOrWhiteSpace(settings.ClientId)
            && !string.IsNullOrWhiteSpace(settings.Tenant);
        if (!configured)
        {
            return new JsonObject
            {
                ["configured"] = false,
                ["authenticated"] = false,
                ["account"] = null,
                ["inProgress"] = false,
                ["message"] = "Microsoft 365 client configuration is missing",
            };
        }

        IAccount? account = null;
        try
        {
            var app = BuildMsalApp(settings);
            account = (await app.GetAccountsAsync()).FirstOrDefault();
        }
        catch (Exception)
        {
            // A malformed public client configuration is reported below without exposing details.
        }

        lock (AuthSync)
        {
            var authenticated = account is not null;
            if (authenticated)
            {
                SignedInAccount = account!.Username;
            }
            return new JsonObject
            {
                ["configured"] = true,
                ["authenticated"] = authenticated,
                ["account"] = account?.Username,
                ["inProgress"] = AuthInProgress,
                ["userCode"] = PendingUserCode,
                ["verificationUrl"] = PendingVerificationUrl,
                ["expiresAt"] = PendingExpiresAt?.ToString("o"),
                ["syncInProgress"] = SyncInProgress,
                ["nextSyncAt"] = NextSyncAt?.ToString("o"),
                ["syncIntervalMinutes"] = settings.SyncIntervalMinutes,
                ["message"] = PendingAuthError
                    ?? (AuthInProgress
                        ? "Enter the device code in the Microsoft sign-in page"
                        : authenticated
                            ? "Signed in"
                            : "Not signed in"),
            };
        }
    }

    private static async Task<JsonNode> StartAuthAsync()
    {
        await AuthOperationGate.WaitAsync(BackgroundCts!.Token);
        try { return await StartAuthCoreAsync(); }
        finally { AuthOperationGate.Release(); }
    }

    private static async Task<JsonNode> StartAuthCoreAsync()
    {
        var settings = LoadSettings();
        if (string.IsNullOrWhiteSpace(settings.ClientId) || string.IsNullOrWhiteSpace(settings.Tenant))
        {
            throw new ArgumentException("Microsoft 365 client configuration is missing");
        }
        var app = BuildMsalApp(settings);
        var codeReady = new TaskCompletionSource<DeviceCodeResult>(TaskCreationOptions.RunContinuationsAsynchronously);
        lock (AuthSync)
        {
            if (AuthInProgress)
            {
                return new JsonObject
                {
                    ["started"] = true,
                    ["inProgress"] = true,
                    ["userCode"] = PendingUserCode,
                    ["verificationUrl"] = PendingVerificationUrl,
                    ["expiresAt"] = PendingExpiresAt?.ToString("o"),
                };
            }
            AuthInProgress = true;
            PendingUserCode = null;
            PendingVerificationUrl = null;
            PendingMessage = null;
            PendingAuthError = null;
            PendingExpiresAt = null;
            AuthCts = CancellationTokenSource.CreateLinkedTokenSource(BackgroundCts!.Token);
            var authCts = AuthCts;
            AuthTask = Task.Run(async () =>
        {
            try
            {
                var result = await app.AcquireTokenWithDeviceCode(MailScopes, deviceCode =>
                {
                    lock (AuthSync)
                    {
                        PendingUserCode = deviceCode.UserCode;
                        PendingVerificationUrl = deviceCode.VerificationUrl;
                        PendingMessage = deviceCode.Message;
                        PendingExpiresAt = deviceCode.ExpiresOn;
                    }
                    codeReady.TrySetResult(deviceCode);
                    return Task.CompletedTask;
                }).ExecuteAsync(authCts.Token);
                lock (AuthSync)
                {
                    SignedInAccount = result.Account.Username;
                    PendingAuthError = null;
                }
            }
            catch (Exception exception)
            {
                codeReady.TrySetException(new InvalidOperationException(AuthErrorText(exception)));
                lock (AuthSync) { PendingAuthError = AuthErrorText(exception); }
            }
            finally
            {
                lock (AuthSync)
                {
                    AuthInProgress = false;
                    if (ReferenceEquals(AuthCts, authCts)) AuthCts = null;
                }
                authCts.Dispose();
            }
        });
        }

        try
        {
            var code = await codeReady.Task.WaitAsync(TimeSpan.FromSeconds(12));
            return new JsonObject
            {
                ["started"] = true,
                ["inProgress"] = true,
                ["userCode"] = code.UserCode,
                ["verificationUrl"] = code.VerificationUrl,
                ["expiresAt"] = code.ExpiresOn.ToString("o"),
            };
        }
        catch (TimeoutException)
        {
            lock (AuthSync)
            {
                AuthCts?.Cancel();
            }
            throw new InvalidOperationException(
                PendingAuthError ?? "Microsoft did not return a device code");
        }
    }

    private static async Task<JsonNode> SignOutAsync()
    {
        await AuthOperationGate.WaitAsync(BackgroundCts!.Token);
        try
        {
            // Do not report sign-out while an earlier mailbox fetch can still
            // finish and write account data to the local cache.
            await SyncGate.WaitAsync(BackgroundCts.Token);
            try { return await SignOutCoreAsync(); }
            finally { SyncGate.Release(); }
        }
        finally { AuthOperationGate.Release(); }
    }

    private static async Task<JsonNode> SignOutCoreAsync()
    {
        Task? authTask;
        lock (AuthSync) { AuthCts?.Cancel(); authTask = AuthTask; }
        if (authTask is not null) await authTask;
        var settings = LoadSettings();
        if (!string.IsNullOrWhiteSpace(settings.ClientId) && !string.IsNullOrWhiteSpace(settings.Tenant))
        {
            try
            {
                var app = BuildMsalApp(settings);
                foreach (var account in await app.GetAccountsAsync())
                {
                    await app.RemoveAsync(account);
                }
            }
            catch (Exception)
            {
                // Clear local state even if the token cache cannot be reached.
            }
        }
        lock (AuthSync)
        {
            SignedInAccount = null;
            PendingUserCode = null;
            PendingVerificationUrl = null;
            PendingMessage = null;
            PendingAuthError = null;
            PendingExpiresAt = null;
            AuthInProgress = false;
        }
        return new JsonObject { ["signedOut"] = true };
    }

    private static JsonNode SyncStatus()
    {
        var settings = LoadSettings();
        return new JsonObject
        {
            ["intervalMinutes"] = settings.SyncIntervalMinutes,
            ["lastSyncAt"] = Store.GetMeta("last_sync_at"),
            ["nextSyncAt"] = NextSyncAt?.ToString("o"),
            ["inProgress"] = SyncInProgress,
            ["configured"] = !string.IsNullOrWhiteSpace(settings.ClientId)
                && !string.IsNullOrWhiteSpace(settings.Tenant),
        };
    }

    private static JsonNode SetSyncInterval(JsonElement parameters)
    {
        lock (SettingsSync)
        {
        var settings = LoadSettings();
        var interval = ReadInt(parameters, "intervalMinutes", settings.SyncIntervalMinutes);
        if (interval is < 1 or > 1440)
        {
            throw new ArgumentException("Sync interval must be between 1 and 1440 minutes");
        }
        settings.SyncIntervalMinutes = interval;
        SaveSettings(settings);
        NextSyncAt = DateTimeOffset.UtcNow.AddMinutes(interval);
        return SyncStatus();

        }
    }

    private static JsonNode PerformCleanup(MailSettings settings)
    {
        var attachmentsBefore = Store.CountAttachments();
        var deletedEmails = Store.DeleteOlderThan(settings.EmailRetentionDays);
        var cleanedAt = DateTimeOffset.UtcNow.ToString("o");
        Store.SetMeta("last_cleanup_at", cleanedAt);
        return new JsonObject
        {
            ["deletedEmails"] = deletedEmails,
            ["deletedAttachments"] = attachmentsBefore - Store.CountAttachments(),
            ["deletedRawAiRecords"] = 0,
            ["cleanedAt"] = cleanedAt,
            ["remainingEmails"] = Store.Count(),
        };
    }

    private static async Task<JsonNode> CleanupAsync(MailSettings settings, CancellationToken cancellationToken)
    {
        await SyncGate.WaitAsync(cancellationToken);
        try { return PerformCleanup(settings); }
        finally { SyncGate.Release(); }
    }

    private static async Task BackgroundLoopAsync(CancellationToken token)
    {
        try
        {
            await Task.Delay(TimeSpan.FromSeconds(5), token);
        }
        catch (OperationCanceledException)
        {
            return;
        }
        while (!token.IsCancellationRequested)
        {
            var settings = LoadSettings();
            NextSyncAt = DateTimeOffset.UtcNow.AddMinutes(settings.SyncIntervalMinutes);
            try
            {
                // Retention is independent of authentication and network availability.
                if (settings.AutomaticCleanup)
                {
                    var lastCleanup = Store.GetMeta("last_cleanup_at");
                    var due = string.IsNullOrWhiteSpace(lastCleanup)
                        || !DateTimeOffset.TryParse(lastCleanup, out var parsed)
                        || parsed < DateTimeOffset.UtcNow.AddHours(-24);
                    if (due) await CleanupAsync(settings, token);
                }
            }
            catch (Exception)
            {
                // Retry cleanup on the next pass, independently of mail sync.
            }
            try
            {
                if (!string.IsNullOrWhiteSpace(settings.ClientId)
                    && !string.IsNullOrWhiteSpace(settings.Tenant))
                {
                    var app = BuildMsalApp(settings);
                    var account = (await app.GetAccountsAsync()).FirstOrDefault();
                    if (account is not null)
                    {
                        await SyncNowAsync(token);
                    }
                }
            }
            catch (OperationCanceledException)
            {
                return;
            }
            catch (Exception)
            {
                // Background sync failures are retried at the next interval.
            }

            try
            {
                await Task.Delay(TimeSpan.FromMinutes(settings.SyncIntervalMinutes), token);
            }
            catch (OperationCanceledException)
            {
                return;
            }
        }
    }

    private static async Task<JsonNode> SyncNowAsync(CancellationToken cancellationToken)
    {
        await SyncGate.WaitAsync(cancellationToken);
        SyncInProgress = true;
        try
        {
            return await SyncNowCoreAsync(cancellationToken);
        }
        finally
        {
            SyncInProgress = false;
            SyncGate.Release();
        }
    }

    private static async Task<JsonNode> SyncNowCoreAsync(CancellationToken cancellationToken)
    {
        var settings = LoadSettings();
        if (string.IsNullOrWhiteSpace(settings.ClientId) || string.IsNullOrWhiteSpace(settings.Tenant))
        {
            throw new ArgumentException("Microsoft 365 client configuration is missing");
        }
        var app = BuildMsalApp(settings);
        var account = (await app.GetAccountsAsync()).FirstOrDefault()
            ?? throw new InvalidOperationException("Sign in to Microsoft 365 first");
        AuthenticationResult token;
        try
        {
            token = await app.AcquireTokenSilent(MailScopes, account).ExecuteAsync(cancellationToken);
        }
        catch (MsalUiRequiredException)
        {
            throw new InvalidOperationException("Sign-in has expired; sign in again");
        }

        using var client = new ImapClient();
        await client.ConnectAsync("outlook.office365.com", 993, SecureSocketOptions.SslOnConnect, cancellationToken);
        await client.AuthenticateAsync(new SaslMechanismOAuth2(token.Account.Username, token.AccessToken), cancellationToken);
        var inbox = client.Inbox;
        await inbox.OpenAsync(FolderAccess.ReadOnly, cancellationToken);
        var messages = new JsonArray();
        var cached = new List<CachedEmail>();
        if (inbox.Count > 0)
        {
            // Reconcile server UIDs against durable cache instead of only fetching the
            // most recent ten. Failures remain missing and are retried on the next pass.
            var accountId = account.HomeAccountId.Identifier.ToLowerInvariant();
            var query = settings.AutomaticCleanup
                ? SearchQuery.DeliveredAfter(DateTime.UtcNow.AddDays(-settings.EmailRetentionDays - 1))
                : SearchQuery.All;
            var uids = await inbox.SearchAsync(query, cancellationToken);
            var states = Store.CacheStates(accountId, "Inbox", inbox.UidValidity);
            var candidates = uids.Select(id =>
            {
                var identity = new CachedEmail(id.ToString(), "Inbox", "", "", null, null, accountId, inbox.UidValidity);
                var exists = states.TryGetValue(identity.CacheId, out var complete);
                return (id, exists, complete);
            }).Where(entry => !entry.complete).ToList();
            // New messages cannot be starved by repeated failures on older bodies.
            var pending = MailBatch.Select(candidates.Select(entry => (entry.id.Id, entry.exists, entry.complete)), 100)
                .Select(id => new UniqueId(id)).ToList();
            var summaries = pending.Count == 0 ? Array.Empty<IMessageSummary>() : await inbox.FetchAsync(
                pending,
                MessageSummaryItems.Envelope | MessageSummaryItems.UniqueId | MessageSummaryItems.InternalDate | MessageSummaryItems.Size, cancellationToken);
            foreach (var summary in summaries)
            {
                var uid = summary.UniqueId.ToString();
                var subject = DecodeHeaderText(summary.Envelope?.Subject);
                var sender = DecodeHeaderText(summary.Envelope?.From?.ToString());
                var received = summary.InternalDate ?? summary.Envelope?.Date;
                // Do not download expired messages again after cleanup. An unknown date
                // cannot be safely retained under an automatic retention policy.
                if (settings.AutomaticCleanup && (received is null || received < DateTimeOffset.UtcNow.AddDays(-settings.EmailRetentionDays)))
                    continue;
                var date = received?.ToUniversalTime().ToString("o");
                string? body = null;
                IReadOnlyList<CachedAttachment>? attachments = null;
                var fetchStatus = "pending";
                try
                {
                    if (summary.Size > AttachmentExtractor.MaxMessageBytes)
                    {
                        fetchStatus = "message_size_limit";
                        throw new InvalidOperationException("Message exceeds local download limit");
                    }
                    // Partial fetch imposes a server-side byte bound even if the size
                    // advertised in the summary is missing or wrong. Some servers do
                    // not implement ranged FETCH; fall back to a full (still bounded)
                    // fetch so legitimate messages are not left bodyless.
                    Stream part;
                    try
                    {
                        part = await inbox.GetStreamAsync(summary.UniqueId, 0, AttachmentExtractor.MaxMessageBytes + 1L, cancellationToken);
                    }
                    catch (OperationCanceledException) { throw; }
                    catch (Exception)
                    {
                        part = await inbox.GetStreamAsync(summary.UniqueId, cancellationToken);
                    }
                    using var limited = new MemoryStream();
                    using (part)
                    {
                        var chunk = new byte[81920];
                        int read;
                        while ((read = await part.ReadAsync(chunk, cancellationToken)) != 0)
                        {
                            if (limited.Length + read > AttachmentExtractor.MaxMessageBytes)
                                throw new InvalidOperationException("Message exceeds local download limit");
                            limited.Write(chunk, 0, read);
                        }
                    }
                    limited.Position = 0;
                    var message = await MimeMessage.LoadAsync(limited, cancellationToken);
                    var extracted = AttachmentExtractor.Extract(message);
                    if (!string.IsNullOrWhiteSpace(message.Subject)) subject = message.Subject;
                    if (message.From.Count > 0) sender = message.From.ToString();
                    var text = ExtractBodyText(message);
                    body = text.Length > 100_000 ? text[..100_000] : text;
                    attachments = extracted;
                    fetchStatus = string.IsNullOrWhiteSpace(body) ? "empty_body" : "downloaded";
                }
                catch (OperationCanceledException) { throw; }
                catch (Exception)
                {
                    // Keep the envelope. A pending/body_error row is retried on the
                    // next synchronization rather than being silently completed.
                    if (fetchStatus == "pending") fetchStatus = "body_error";
                }
                var item = new CachedEmail(uid, "Inbox", subject, sender, date, body, account.HomeAccountId.Identifier.ToLowerInvariant(), inbox.UidValidity, attachments, fetchStatus);
                messages.Add(new JsonObject
                {
                    ["uid"] = item.CacheId,
                    ["subject"] = subject,
                    ["from"] = sender,
                    ["date"] = date,
                });
                cached.Add(item);
            }
        }
        var total = inbox.Count;
        await client.DisconnectAsync(true, cancellationToken);
        var cachedTotal = Store.Upsert(cached);
        var syncedAt = DateTimeOffset.UtcNow.ToString("o");
        Store.SetMeta("last_sync_at", syncedAt);
        return new JsonObject
        {
            ["mailbox"] = "Inbox",
            ["total"] = total,
            ["fetched"] = messages.Count,
            ["cached"] = cachedTotal,
            ["messages"] = messages,
            ["syncedAt"] = syncedAt,
            ["message"] = "Reconciled a batch of Inbox messages; missing bodies will be retried",
        };
    }

    private static string DecodeHeaderText(string? value)
    {
        if (string.IsNullOrWhiteSpace(value)) return "";
        if (!value.Contains("=?", StringComparison.Ordinal)) return value;
        try
        {
            return Rfc2047.DecodeText(Encoding.UTF8.GetBytes(value));
        }
        catch
        {
            return value;
        }
    }

    private static string ExtractBodyText(MimeMessage message)
    {
        var text = message.TextBody;
        if (!string.IsNullOrWhiteSpace(text)) return text;
        text = message.HtmlBody;
        if (!string.IsNullOrWhiteSpace(text)) return text;
        var builder = new StringBuilder();
        foreach (var part in message.BodyParts)
        {
            if (part is not TextPart textPart || textPart.IsAttachment) continue;
            var content = textPart.Text;
            if (string.IsNullOrWhiteSpace(content)) continue;
            if (builder.Length > 0) builder.AppendLine();
            builder.Append(content);
        }
        return builder.ToString();
    }

    private static string AuthErrorText(Exception exception)
    {
        return exception switch
        {
            MsalUiRequiredException => "Microsoft sign-in requires interactive authentication",
            MsalServiceException service => AuthServiceErrorText(service),
            MsalClientException client => $"Microsoft client configuration error: {client.ErrorCode}",
            _ => "Microsoft sign-in failed",
        };
    }

    private static string AuthServiceErrorText(MsalServiceException service)
    {
        var aadsts = Regex.Match(service.Message ?? "", @"AADSTS\d+").Value;
        var hint = aadsts switch
        {
            "AADSTS50059" => "The tenant is missing. Set Tenant to your Directory (tenant) ID or domain instead of common.",
            "AADSTS700016" => "The Client ID is not registered in this tenant. Check the Client ID and Tenant.",
            "AADSTS7000218" => "Public client flows are disabled for this app registration, or it expects a client secret.",
            "AADSTS9002327" or "AADSTS9002328" => "This registration is configured as a single-page app. Use a public/native client registration.",
            "AADSTS50011" => "The redirect URI does not match the Entra app registration.",
            "AADSTS65001" => "The tenant has not consented to this application.",
            _ => "Check the Client ID, Tenant (use your tenant ID or domain, not common), redirect URI and public-client settings.",
        };
        var code = string.IsNullOrWhiteSpace(aadsts) ? service.ErrorCode : $"{service.ErrorCode} · {aadsts}";
        return $"Microsoft sign-in error: {code}. {hint}";
    }

    private static MailSettings LoadSettings()
    {
        lock (SettingsSync)
        {
        if (!File.Exists(SettingsPath))
        {
            return new MailSettings();
        }
        try
        {
            return JsonSerializer.Deserialize<MailSettings>(File.ReadAllText(SettingsPath), JsonOptions)
                ?? new MailSettings();
        }
        catch (JsonException)
        {
            return new MailSettings();
        }

        }
    }

    private static void SaveSettings(MailSettings settings)
    {
        lock (SettingsSync)
        {
        Directory.CreateDirectory(SettingsDirectory);
        var temporary = SettingsPath + ".tmp";
        File.WriteAllText(temporary, JsonSerializer.Serialize(settings, JsonOptions));
        File.Move(temporary, SettingsPath, overwrite: true);

        }
    }

    private static string ReadString(JsonElement parameters, string name, string fallback)
    {
        return parameters.ValueKind == JsonValueKind.Object
            && parameters.TryGetProperty(name, out var value)
            && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? fallback
            : fallback;
    }

    private static int ReadInt(JsonElement parameters, string name, int fallback)
    {
        return parameters.ValueKind == JsonValueKind.Object
            && parameters.TryGetProperty(name, out var value)
            && value.TryGetInt32(out var result)
            ? result
            : fallback;
    }

    private static bool ReadBool(JsonElement parameters, string name, bool fallback)
    {
        return parameters.ValueKind == JsonValueKind.Object
            && parameters.TryGetProperty(name, out var value)
            && (value.ValueKind == JsonValueKind.True || value.ValueKind == JsonValueKind.False)
            ? value.GetBoolean()
            : fallback;
    }

    private static async Task WriteSuccessAsync(StreamWriter writer, string? id, JsonNode? result)
    {
        var response = new JsonObject
        {
            ["id"] = id,
            ["ok"] = true,
            ["result"] = result,
        };
        await writer.WriteLineAsync(response.ToJsonString(JsonOptions));
    }

    private static async Task WriteErrorAsync(StreamWriter writer, string? id, string error)
    {
        var response = new JsonObject
        {
            ["id"] = id,
            ["ok"] = false,
            ["error"] = error,
        };
        await writer.WriteLineAsync(response.ToJsonString(JsonOptions));
    }
}
