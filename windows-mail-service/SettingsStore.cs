using System.Text.Json;
using System.Text.RegularExpressions;

namespace CoursePlanner.MailService;

internal sealed class MailServiceException(string message) : Exception(message);

internal sealed class MailSettings
{
    public string ClientId { get; set; } = "";
    public string Tenant { get; set; } = "";
    public string RedirectUri { get; set; } = "http://localhost:53682/";
    public int EmailRetentionDays { get; set; } = 30;
    public int RawAiRetentionDays { get; set; } = 30;
    public bool AutomaticCleanup { get; set; } = true;
    public int SyncIntervalMinutes { get; set; } = 15;

    public MailSettings Clone() => new()
    {
        ClientId = ClientId,
        Tenant = Tenant,
        RedirectUri = RedirectUri,
        EmailRetentionDays = EmailRetentionDays,
        RawAiRetentionDays = RawAiRetentionDays,
        AutomaticCleanup = AutomaticCleanup,
        SyncIntervalMinutes = SyncIntervalMinutes,
    };

    public bool HasAuthConfig =>
        !string.IsNullOrWhiteSpace(ClientId) && !string.IsNullOrWhiteSpace(Tenant);
}

internal sealed class SettingsStore
{
    private static readonly Regex ValidTenantPattern = new(
        @"^[A-Za-z0-9][A-Za-z0-9.-]{0,127}$",
        RegexOptions.Compiled);

    public static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = false,
    };

    private readonly string _directory;
    private readonly string _path;
    private readonly object _sync = new();
    private MailSettings? _cached;

    public SettingsStore(string directory)
    {
        _directory = directory;
        _path = Path.Combine(directory, "settings.json");
    }

    public MailSettings Load()
    {
        lock (_sync)
        {
            if (_cached is not null)
            {
                return _cached.Clone();
            }
            if (!File.Exists(_path))
            {
                _cached = new MailSettings();
                return _cached.Clone();
            }
            try
            {
                _cached = JsonSerializer.Deserialize<MailSettings>(File.ReadAllText(_path), JsonOptions)
                    ?? new MailSettings();
            }
            catch (JsonException)
            {
                _cached = new MailSettings();
            }
            return _cached.Clone();
        }
    }

    public MailSettings Update(Action<MailSettings> mutate)
    {
        lock (_sync)
        {
            var current = Load();
            mutate(current);
            Directory.CreateDirectory(_directory);
            var temporary = _path + ".tmp";
            File.WriteAllText(temporary, JsonSerializer.Serialize(current, JsonOptions));
            File.Move(temporary, _path, overwrite: true);
            _cached = current.Clone();
            return current;
        }
    }

    public static void ValidateAuthConfig(string clientId, string tenant, string redirectUri)
    {
        var trimmedClient = clientId.Trim();
        var trimmedTenant = tenant.Trim();
        if (string.IsNullOrWhiteSpace(trimmedClient) || string.IsNullOrWhiteSpace(trimmedTenant))
        {
            throw new ArgumentException("Client ID and tenant are required");
        }
        if (!Guid.TryParse(trimmedClient, out _))
        {
            throw new ArgumentException("Client ID must be a valid GUID");
        }
        if (!ValidTenantPattern.IsMatch(trimmedTenant) || trimmedTenant.Contains("..", StringComparison.Ordinal))
        {
            throw new ArgumentException("Tenant must be a valid directory ID, domain, or tenant alias");
        }
        if (!Uri.TryCreate(redirectUri.Trim(), UriKind.Absolute, out var redirect)
            || (redirect.Scheme != "http" && redirect.Scheme != "https"))
        {
            throw new ArgumentException("Redirect URI must be an absolute http(s) URI");
        }
    }
}
