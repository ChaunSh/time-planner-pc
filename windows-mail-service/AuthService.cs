using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Microsoft.Identity.Client;

namespace CoursePlanner.MailService;

internal sealed class AuthService
{
    public static readonly string[] MailScopes =
    {
        "https://outlook.office.com/IMAP.AccessAsUser.All",
        "offline_access",
    };

    private readonly SettingsStore _settingsStore;
    private readonly object _sync = new();
    private readonly SemaphoreSlim _operationGate = new(1, 1);

    private IPublicClientApplication? _cachedApp;
    private (string ClientId, string Tenant, string RedirectUri)? _cachedAppKey;

    private CancellationTokenSource? _authCts;
    private Task? _authTask;
    private bool _authInProgress;
    private string? _pendingUserCode;
    private string? _pendingVerificationUrl;
    private string? _pendingMessage;
    private string? _pendingAuthError;
    private DateTimeOffset? _pendingExpiresAt;
    private string? _signedInAccount;

    public AuthService(SettingsStore settingsStore)
    {
        _settingsStore = settingsStore;
    }

    public void InvalidateClient()
    {
        lock (_sync)
        {
            _cachedApp = null;
            _cachedAppKey = null;
        }
    }

    public IPublicClientApplication GetOrCreateApp(MailSettings settings)
    {
        var key = (settings.ClientId.Trim(), settings.Tenant.Trim(), settings.RedirectUri.Trim());
        lock (_sync)
        {
            if (_cachedApp is not null && _cachedAppKey == key)
            {
                return _cachedApp;
            }
            var authority = $"https://login.microsoftonline.com/{key.Item2}";
            var app = PublicClientApplicationBuilder
                .Create(key.Item1)
                .WithAuthority(authority)
                .WithRedirectUri(key.Item3)
                .Build();
            TokenCacheHelper.EnablePersistence(app.UserTokenCache);
            _cachedApp = app;
            _cachedAppKey = key;
            return app;
        }
    }

    public async Task<string> CurrentAccountIdAsync()
    {
        var settings = _settingsStore.Load();
        if (!settings.HasAuthConfig)
            throw new MailServiceException("Sign in to Microsoft 365 first");
        var account = (await GetOrCreateApp(settings).GetAccountsAsync()).FirstOrDefault()
            ?? throw new MailServiceException("Sign in to Microsoft 365 first");
        return account.HomeAccountId.Identifier.ToLowerInvariant();
    }

    public async Task<bool> HasSignedInAccountAsync(MailSettings settings)
    {
        if (!settings.HasAuthConfig) return false;
        var account = (await GetOrCreateApp(settings).GetAccountsAsync()).FirstOrDefault();
        return account is not null;
    }

    public async Task<(IAccount Account, AuthenticationResult Token)> AcquireMailTokenSilentAsync(
        MailSettings settings,
        CancellationToken cancellationToken)
    {
        if (!settings.HasAuthConfig)
        {
            throw new ArgumentException("Microsoft 365 client configuration is missing");
        }
        var app = GetOrCreateApp(settings);
        var account = (await app.GetAccountsAsync()).FirstOrDefault()
            ?? throw new MailServiceException("Sign in to Microsoft 365 first");
        try
        {
            var token = await app.AcquireTokenSilent(MailScopes, account).ExecuteAsync(cancellationToken);
            return (account, token);
        }
        catch (MsalUiRequiredException)
        {
            throw new MailServiceException("Sign-in has expired; sign in again");
        }
    }

    public async Task<JsonNode> GetAuthStatusAsync(SyncStatusSnapshot syncStatus)
    {
        var settings = _settingsStore.Load();
        if (!settings.HasAuthConfig)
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
            account = (await GetOrCreateApp(settings).GetAccountsAsync()).FirstOrDefault();
        }
        catch (Exception)
        {
            // A malformed public client configuration is reported below without exposing details.
        }

        lock (_sync)
        {
            var authenticated = account is not null;
            if (authenticated)
            {
                _signedInAccount = account!.Username;
            }
            return new JsonObject
            {
                ["configured"] = true,
                ["authenticated"] = authenticated,
                ["account"] = account?.Username,
                ["inProgress"] = _authInProgress,
                ["userCode"] = _pendingUserCode,
                ["verificationUrl"] = _pendingVerificationUrl,
                ["expiresAt"] = _pendingExpiresAt?.ToString("o"),
                ["syncInProgress"] = syncStatus.InProgress,
                ["nextSyncAt"] = syncStatus.NextSyncAt?.ToString("o"),
                ["syncIntervalMinutes"] = settings.SyncIntervalMinutes,
                ["message"] = _pendingAuthError
                    ?? (_authInProgress
                        ? "Enter the device code in the Microsoft sign-in page"
                        : authenticated
                            ? "Signed in"
                            : "Not signed in"),
            };
        }
    }

    public async Task<JsonNode> StartAuthAsync(CancellationToken serviceToken)
    {
        await _operationGate.WaitAsync(serviceToken);
        try { return await StartAuthCoreAsync(serviceToken); }
        finally { _operationGate.Release(); }
    }

    private async Task<JsonNode> StartAuthCoreAsync(CancellationToken serviceToken)
    {
        var settings = _settingsStore.Load();
        if (!settings.HasAuthConfig)
        {
            throw new ArgumentException("Microsoft 365 client configuration is missing");
        }
        var app = GetOrCreateApp(settings);
        var codeReady = new TaskCompletionSource<DeviceCodeResult>(TaskCreationOptions.RunContinuationsAsynchronously);
        Task? spawnedTask;
        lock (_sync)
        {
            if (_authInProgress)
            {
                return new JsonObject
                {
                    ["started"] = true,
                    ["inProgress"] = true,
                    ["userCode"] = _pendingUserCode,
                    ["verificationUrl"] = _pendingVerificationUrl,
                    ["expiresAt"] = _pendingExpiresAt?.ToString("o"),
                };
            }
            _authInProgress = true;
            _pendingUserCode = null;
            _pendingVerificationUrl = null;
            _pendingMessage = null;
            _pendingAuthError = null;
            _pendingExpiresAt = null;
            _authCts = CancellationTokenSource.CreateLinkedTokenSource(serviceToken);
            var authCts = _authCts;
            _authTask = Task.Run(async () =>
            {
                try
                {
                    var result = await app.AcquireTokenWithDeviceCode(MailScopes, deviceCode =>
                    {
                        lock (_sync)
                        {
                            _pendingUserCode = deviceCode.UserCode;
                            _pendingVerificationUrl = deviceCode.VerificationUrl;
                            _pendingMessage = deviceCode.Message;
                            _pendingExpiresAt = deviceCode.ExpiresOn;
                        }
                        codeReady.TrySetResult(deviceCode);
                        return Task.CompletedTask;
                    }).ExecuteAsync(authCts.Token);
                    lock (_sync)
                    {
                        _signedInAccount = result.Account.Username;
                        _pendingAuthError = null;
                    }
                }
                catch (Exception exception)
                {
                    var errorText = AuthErrorText(exception);
                    codeReady.TrySetException(new MailServiceException(errorText));
                    lock (_sync) { _pendingAuthError = errorText; }
                }
                finally
                {
                    lock (_sync)
                    {
                        _authInProgress = false;
                        if (ReferenceEquals(_authCts, authCts)) _authCts = null;
                    }
                    authCts.Dispose();
                }
            });
            spawnedTask = _authTask;
        }

        try
        {
            var code = await codeReady.Task.WaitAsync(TimeSpan.FromSeconds(12), serviceToken);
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
            lock (_sync) { _authCts?.Cancel(); }
            if (spawnedTask is not null)
            {
                try { await spawnedTask.WaitAsync(TimeSpan.FromSeconds(3)); }
                catch { }
            }
            string? pendingError;
            lock (_sync) { pendingError = _pendingAuthError; }
            throw new MailServiceException(pendingError ?? "Microsoft did not return a device code");
        }
    }

    public async Task<JsonNode> SignOutAsync(Func<Func<Task<JsonNode>>, Task<JsonNode>> runUnderSyncGate, CancellationToken serviceToken)
    {
        await _operationGate.WaitAsync(serviceToken);
        try
        {
            // Do not report sign-out while an earlier mailbox fetch can still
            // finish and write account data to the local cache.
            return await runUnderSyncGate(SignOutCoreAsync);
        }
        finally { _operationGate.Release(); }
    }

    private async Task<JsonNode> SignOutCoreAsync()
    {
        await CancelPendingAuthAsync();
        var settings = _settingsStore.Load();
        if (settings.HasAuthConfig)
        {
            try
            {
                var app = GetOrCreateApp(settings);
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
        lock (_sync)
        {
            _signedInAccount = null;
            _pendingUserCode = null;
            _pendingVerificationUrl = null;
            _pendingMessage = null;
            _pendingAuthError = null;
            _pendingExpiresAt = null;
            _authInProgress = false;
        }
        return new JsonObject { ["signedOut"] = true };
    }

    public async Task CancelPendingAuthAsync()
    {
        Task? authTask;
        lock (_sync) { _authCts?.Cancel(); authTask = _authTask; }
        if (authTask is not null)
        {
            try { await authTask; } catch { }
        }
    }

    private static string AuthErrorText(Exception exception) => exception switch
    {
        MsalUiRequiredException => "Microsoft sign-in requires interactive authentication",
        MsalServiceException service => AuthServiceErrorText(service),
        MsalClientException client => $"Microsoft client configuration error: {client.ErrorCode}",
        _ => "Microsoft sign-in failed",
    };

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
}
