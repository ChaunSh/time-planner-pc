using System.IO.Pipes;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using MailKit;
using MailKit.Net.Imap;
using MailKit.Security;
using Microsoft.Identity.Client;
using MimeKit;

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
    private const string ServiceVersion = "0.1.0";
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
        var pipeName = "courseplanner-mail-v1";
        for (var index = 0; index < args.Length - 1; index++)
        {
            if (args[index] == "--pipe")
            {
                pipeName = args[index + 1];
            }
        }

        Directory.CreateDirectory(SettingsDirectory);
        Store.Initialize();
        BackgroundCts = new CancellationTokenSource();
        _ = BackgroundLoopAsync(BackgroundCts.Token);
        PipeName = pipeName;
        Console.Error.WriteLine($"Course Planner mail service v{ServiceVersion} listening on {pipeName}");
        while (true)
        {
            using var server = new NamedPipeServerStream(
                pipeName,
                PipeDirection.InOut,
                1,
                PipeTransmissionMode.Byte,
                PipeOptions.CurrentUserOnly,
                1 << 20,
                1 << 20);
            await server.WaitForConnectionAsync();
            var shouldExit = await HandleClientAsync(server);
            if (shouldExit)
            {
                break;
            }
        }
        BackgroundCts?.Cancel();
        BackgroundCts?.Dispose();
        Console.Error.WriteLine("Course Planner mail service stopped");
        return 0;
    }

    private static async Task<bool> HandleClientAsync(Stream stream)
    {
        using var reader = new StreamReader(stream, Encoding.UTF8, false, 4096, leaveOpen: true);
        using var writer = new StreamWriter(stream, new UTF8Encoding(false), 4096, leaveOpen: true)
        {
            AutoFlush = true,
        };
        var line = await reader.ReadLineAsync();
        if (line is null || line.Length > 1_048_576)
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
                    result = await SyncNowAsync();
                    break;
                case "get_retention":
                    var retention = LoadSettings();
                    result = new JsonObject
                    {
                        ["emailRetentionDays"] = retention.EmailRetentionDays,
                        ["rawAiRetentionDays"] = retention.RawAiRetentionDays,
                        ["automaticCleanup"] = retention.AutomaticCleanup,
                        ["lastCleanupAt"] = Store.GetMeta("last_cleanup_at"),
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
                    result = PerformCleanup(cleanupSettings);
                    break;
                case "cache_stats":
                    result = new JsonObject
                    {
                        ["cachedEmails"] = Store.Count(),
                        ["lastSyncAt"] = Store.GetMeta("last_sync_at"),
                        ["lastCleanupAt"] = Store.GetMeta("last_cleanup_at"),
                    };
                    break;
                case "list_cached_emails":
                    result = ListCachedEmails(parameters);
                    break;
                case "read_cached_email":
                    result = ReadCachedEmail(parameters);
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

    private static JsonNode ListCachedEmails(JsonElement parameters)
    {
        var limit = Math.Clamp(ReadInt(parameters, "limit", 20), 1, 100);
        var emails = new JsonArray();
        foreach (var email in Store.ListCached(limit))
        {
            emails.Add(new JsonObject
            {
                ["uid"] = email.Uid,
                ["folder"] = email.Folder,
                ["subject"] = email.Subject,
                ["from"] = email.Sender,
                ["receivedAt"] = email.ReceivedAt,
                ["hasBody"] = !string.IsNullOrWhiteSpace(email.BodyText),
            });
        }
        return new JsonObject { ["emails"] = emails };
    }

    private static JsonNode ReadCachedEmail(JsonElement parameters)
    {
        var uid = ReadString(parameters, "uid", "");
        if (string.IsNullOrWhiteSpace(uid))
        {
            throw new ArgumentException("Cached email UID is required");
        }
        var email = Store.GetCached(uid)
            ?? throw new InvalidOperationException("Cached email was not found");
        if (string.IsNullOrWhiteSpace(email.BodyText))
        {
            throw new InvalidOperationException("Cached email has no body text; sync again");
        }
        return new JsonObject
        {
            ["uid"] = email.Uid,
            ["folder"] = email.Folder,
            ["subject"] = email.Subject,
            ["from"] = email.Sender,
            ["receivedAt"] = email.ReceivedAt,
            ["text"] = email.BodyText.Length > 100_000
                ? email.BodyText[..100_000]
                : email.BodyText,
        };
    }

    private static JsonNode SetRetention(JsonElement parameters)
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
            ["lastCleanupAt"] = null,
        };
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
        var settings = LoadSettings();
        if (string.IsNullOrWhiteSpace(settings.ClientId) || string.IsNullOrWhiteSpace(settings.Tenant))
        {
            throw new ArgumentException("Microsoft 365 client configuration is missing");
        }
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
        }

        var app = BuildMsalApp(settings);
        var codeReady = new TaskCompletionSource<DeviceCodeResult>(TaskCreationOptions.RunContinuationsAsynchronously);
        _ = Task.Run(async () =>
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
                }).ExecuteAsync();
                lock (AuthSync)
                {
                    SignedInAccount = result.Account.Username;
                    PendingAuthError = null;
                }
            }
            catch (Exception exception)
            {
                lock (AuthSync)
                {
                    PendingAuthError = AuthErrorText(exception);
                }
            }
            finally
            {
                lock (AuthSync)
                {
                    AuthInProgress = false;
                }
            }
        });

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
                AuthInProgress = false;
            }
            throw new InvalidOperationException(
                PendingAuthError ?? "Microsoft did not return a device code");
        }
    }

    private static async Task<JsonNode> SignOutAsync()
    {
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

    private static JsonNode PerformCleanup(MailSettings settings)
    {
        var deletedEmails = Store.DeleteOlderThan(settings.EmailRetentionDays);
        var cleanedAt = DateTimeOffset.UtcNow.ToString("o");
        Store.SetMeta("last_cleanup_at", cleanedAt);
        return new JsonObject
        {
            ["deletedEmails"] = deletedEmails,
            ["deletedAttachments"] = 0,
            ["deletedRawAiRecords"] = 0,
            ["cleanedAt"] = cleanedAt,
            ["remainingEmails"] = Store.Count(),
        };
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
                if (!string.IsNullOrWhiteSpace(settings.ClientId)
                    && !string.IsNullOrWhiteSpace(settings.Tenant))
                {
                    var app = BuildMsalApp(settings);
                    var account = (await app.GetAccountsAsync()).FirstOrDefault();
                    if (account is not null)
                    {
                        await SyncNowAsync();
                        if (settings.AutomaticCleanup)
                        {
                            var lastCleanup = Store.GetMeta("last_cleanup_at");
                            var due = string.IsNullOrWhiteSpace(lastCleanup)
                                || !DateTimeOffset.TryParse(lastCleanup, out var parsed)
                                || parsed < DateTimeOffset.UtcNow.AddHours(-24);
                            if (due)
                            {
                                PerformCleanup(settings);
                            }
                        }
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

    private static async Task<JsonNode> SyncNowAsync()
    {
        await SyncGate.WaitAsync();
        SyncInProgress = true;
        try
        {
            return await SyncNowCoreAsync();
        }
        finally
        {
            SyncInProgress = false;
            SyncGate.Release();
        }
    }

    private static async Task<JsonNode> SyncNowCoreAsync()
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
            token = await app.AcquireTokenSilent(MailScopes, account).ExecuteAsync();
        }
        catch (MsalUiRequiredException)
        {
            throw new InvalidOperationException("Sign-in has expired; sign in again");
        }

        using var client = new ImapClient();
        await client.ConnectAsync("outlook.office365.com", 993, SecureSocketOptions.SslOnConnect);
        await client.AuthenticateAsync(new SaslMechanismOAuth2(token.Account.Username, token.AccessToken));
        var inbox = client.Inbox;
        await inbox.OpenAsync(FolderAccess.ReadOnly);
        var messages = new JsonArray();
        var cached = new List<CachedEmail>();
        if (inbox.Count > 0)
        {
            var start = Math.Max(0, inbox.Count - 10);
            var summaries = await inbox.FetchAsync(
                start,
                inbox.Count - 1,
                MessageSummaryItems.Envelope | MessageSummaryItems.UniqueId);
            foreach (var summary in summaries)
            {
                var uid = summary.UniqueId.ToString();
                var subject = summary.Envelope?.Subject ?? "";
                var sender = summary.Envelope?.From?.ToString() ?? "";
                var date = summary.Envelope?.Date?.ToString("o");
                var body = "";
                try
                {
                    var message = await inbox.GetMessageAsync(summary.UniqueId);
                    body = message.TextBody ?? message.HtmlBody ?? "";
                    if (body.Length > 100_000)
                    {
                        body = body[..100_000];
                    }
                }
                catch (Exception)
                {
                    // A body fetch failure must not drop the cached envelope.
                }
                messages.Add(new JsonObject
                {
                    ["uid"] = uid,
                    ["subject"] = subject,
                    ["from"] = sender,
                    ["date"] = date,
                });
                cached.Add(new CachedEmail(uid, "Inbox", subject, sender, date, body));
            }
        }
        var total = inbox.Count;
        await client.DisconnectAsync(true);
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
            ["message"] = "Fetched envelope metadata only; message bodies were not read",
        };
    }

    private static string AuthErrorText(Exception exception)
    {
        return exception switch
        {
            MsalUiRequiredException => "Microsoft sign-in requires interactive authentication",
            MsalServiceException service => $"Microsoft sign-in error: {service.ErrorCode}",
            MsalClientException client => $"Microsoft client configuration error: {client.ErrorCode}",
            _ => "Microsoft sign-in failed",
        };
    }

    private static MailSettings LoadSettings()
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

    private static void SaveSettings(MailSettings settings)
    {
        Directory.CreateDirectory(SettingsDirectory);
        var temporary = SettingsPath + ".tmp";
        File.WriteAllText(temporary, JsonSerializer.Serialize(settings, JsonOptions));
        File.Move(temporary, SettingsPath, overwrite: true);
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
