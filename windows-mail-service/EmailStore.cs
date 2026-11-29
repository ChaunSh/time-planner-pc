using Microsoft.Data.Sqlite;

namespace CoursePlanner.MailService;

internal sealed record CachedEmail(
    string Uid,
    string Folder,
    string Subject,
    string Sender,
    string? ReceivedAt,
    string? BodyText);

internal sealed class EmailStore
{
    private readonly string _connectionString;

    public EmailStore(string path)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        _connectionString = new SqliteConnectionStringBuilder
        {
            DataSource = path,
            Mode = SqliteOpenMode.ReadWriteCreate,
            Cache = SqliteCacheMode.Shared,
        }.ToString();
    }

    public void Initialize()
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS emails (
                uid TEXT PRIMARY KEY NOT NULL,
                folder TEXT NOT NULL,
                subject TEXT NOT NULL,
                sender TEXT NOT NULL,
                received_at TEXT,
                body_text TEXT,
                cached_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_emails_received ON emails(received_at);
            CREATE TABLE IF NOT EXISTS mail_meta (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            );
            """;
        command.ExecuteNonQuery();
        try
        {
            using var alter = connection.CreateCommand();
            alter.CommandText = "ALTER TABLE emails ADD COLUMN body_text TEXT";
            alter.ExecuteNonQuery();
        }
        catch (SqliteException)
        {
            // Column already exists on an upgraded database.
        }
    }

    public int Count()
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = "SELECT COUNT(*) FROM emails";
        return Convert.ToInt32(command.ExecuteScalar());
    }

    public int Upsert(IReadOnlyCollection<CachedEmail> emails)
    {
        if (emails.Count == 0)
        {
            return Count();
        }
        using var connection = Open();
        using var transaction = connection.BeginTransaction();
        using var command = connection.CreateCommand();
        command.Transaction = transaction;
        command.CommandText = """
            INSERT INTO emails (uid, folder, subject, sender, received_at, body_text, cached_at)
            VALUES ($uid, $folder, $subject, $sender, $received, $body, $cached)
            ON CONFLICT(uid) DO UPDATE SET
                folder = excluded.folder,
                subject = excluded.subject,
                sender = excluded.sender,
                received_at = excluded.received_at,
                body_text = COALESCE(excluded.body_text, emails.body_text),
                cached_at = excluded.cached_at;
            """;
        var uid = command.Parameters.Add("$uid", SqliteType.Text);
        var folder = command.Parameters.Add("$folder", SqliteType.Text);
        var subject = command.Parameters.Add("$subject", SqliteType.Text);
        var sender = command.Parameters.Add("$sender", SqliteType.Text);
        var received = command.Parameters.Add("$received", SqliteType.Text);
        var body = command.Parameters.Add("$body", SqliteType.Text);
        var cached = command.Parameters.Add("$cached", SqliteType.Text);
        var now = DateTimeOffset.UtcNow.ToString("o");
        foreach (var email in emails)
        {
            uid.Value = email.Uid;
            folder.Value = email.Folder;
            subject.Value = email.Subject;
            sender.Value = email.Sender;
            received.Value = (object?)email.ReceivedAt ?? DBNull.Value;
            body.Value = (object?)email.BodyText ?? DBNull.Value;
            cached.Value = now;
            command.ExecuteNonQuery();
        }
        transaction.Commit();
        return Count();
    }

    public List<CachedEmail> ListCached(int limit)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT uid, folder, subject, sender, received_at, body_text
            FROM emails ORDER BY received_at DESC LIMIT $limit
            """;
        command.Parameters.AddWithValue("$limit", limit);
        var result = new List<CachedEmail>();
        using var reader = command.ExecuteReader();
        while (reader.Read())
        {
            result.Add(new CachedEmail(
                reader.GetString(0),
                reader.GetString(1),
                reader.GetString(2),
                reader.GetString(3),
                reader.IsDBNull(4) ? null : reader.GetString(4),
                reader.IsDBNull(5) ? null : reader.GetString(5)));
        }
        return result;
    }

    public CachedEmail? GetCached(string uid)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT uid, folder, subject, sender, received_at, body_text
            FROM emails WHERE uid = $uid
            """;
        command.Parameters.AddWithValue("$uid", uid);
        using var reader = command.ExecuteReader();
        if (!reader.Read())
        {
            return null;
        }
        return new CachedEmail(
            reader.GetString(0),
            reader.GetString(1),
            reader.GetString(2),
            reader.GetString(3),
            reader.IsDBNull(4) ? null : reader.GetString(4),
            reader.IsDBNull(5) ? null : reader.GetString(5));
    }

    public int DeleteOlderThan(int days)
    {
        var cutoff = DateTimeOffset.UtcNow.AddDays(-days).ToString("o");
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = "DELETE FROM emails WHERE received_at IS NOT NULL AND received_at < $cutoff";
        command.Parameters.AddWithValue("$cutoff", cutoff);
        return command.ExecuteNonQuery();
    }

    public string? GetMeta(string key)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = "SELECT value FROM mail_meta WHERE key = $key";
        command.Parameters.AddWithValue("$key", key);
        return command.ExecuteScalar() as string;
    }

    public void SetMeta(string key, string value)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            INSERT INTO mail_meta (key, value) VALUES ($key, $value)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value;
            """;
        command.Parameters.AddWithValue("$key", key);
        command.Parameters.AddWithValue("$value", value);
        command.ExecuteNonQuery();
    }

    private SqliteConnection Open()
    {
        var connection = new SqliteConnection(_connectionString);
        connection.Open();
        return connection;
    }
}
