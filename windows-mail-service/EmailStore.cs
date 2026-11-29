using Microsoft.Data.Sqlite;

namespace CoursePlanner.MailService;

internal sealed record CachedEmail(
    string Uid,
    string Folder,
    string Subject,
    string Sender,
    string? ReceivedAt);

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
                cached_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_emails_received ON emails(received_at);
            CREATE TABLE IF NOT EXISTS mail_meta (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            );
            """;
        command.ExecuteNonQuery();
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
            INSERT INTO emails (uid, folder, subject, sender, received_at, cached_at)
            VALUES ($uid, $folder, $subject, $sender, $received, $cached)
            ON CONFLICT(uid) DO UPDATE SET
                folder = excluded.folder,
                subject = excluded.subject,
                sender = excluded.sender,
                received_at = excluded.received_at,
                cached_at = excluded.cached_at;
            """;
        var uid = command.Parameters.Add("$uid", SqliteType.Text);
        var folder = command.Parameters.Add("$folder", SqliteType.Text);
        var subject = command.Parameters.Add("$subject", SqliteType.Text);
        var sender = command.Parameters.Add("$sender", SqliteType.Text);
        var received = command.Parameters.Add("$received", SqliteType.Text);
        var cached = command.Parameters.Add("$cached", SqliteType.Text);
        var now = DateTimeOffset.UtcNow.ToString("o");
        foreach (var email in emails)
        {
            uid.Value = email.Uid;
            folder.Value = email.Folder;
            subject.Value = email.Subject;
            sender.Value = email.Sender;
            received.Value = (object?)email.ReceivedAt ?? DBNull.Value;
            cached.Value = now;
            command.ExecuteNonQuery();
        }
        transaction.Commit();
        return Count();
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
