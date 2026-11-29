using System.IO.Pipes;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace CoursePlanner.MailService;

internal sealed class MailSettings
{
    public string ClientId { get; set; } = "";
    public string Tenant { get; set; } = "";
    public string RedirectUri { get; set; } = "http://localhost:53682/";
    public int EmailRetentionDays { get; set; } = 30;
    public int RawAiRetentionDays { get; set; } = 30;
    public bool AutomaticCleanup { get; set; } = true;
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
    private static string PipeName = "courseplanner-mail-v1";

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
                    result = AuthStatus();
                    break;
                case "get_retention":
                    var retention = LoadSettings();
                    result = new JsonObject
                    {
                        ["emailRetentionDays"] = retention.EmailRetentionDays,
                        ["rawAiRetentionDays"] = retention.RawAiRetentionDays,
                        ["automaticCleanup"] = retention.AutomaticCleanup,
                        ["lastCleanupAt"] = null,
                    };
                    break;
                case "set_retention":
                    result = SetRetention(parameters);
                    break;
                case "cleanup":
                    result = new JsonObject
                    {
                        ["deletedEmails"] = 0,
                        ["deletedAttachments"] = 0,
                        ["deletedRawAiRecords"] = 0,
                        ["message"] = "No local email cache exists yet",
                    };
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

    private static JsonNode AuthStatus()
    {
        var settings = LoadSettings();
        var configured = !string.IsNullOrWhiteSpace(settings.ClientId)
            && !string.IsNullOrWhiteSpace(settings.Tenant);
        return new JsonObject
        {
            ["configured"] = configured,
            ["authenticated"] = false,
            ["account"] = null,
            ["message"] = configured
                ? "OAuth/IMAP is not implemented in this service build"
                : "Microsoft 365 client configuration is missing",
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
