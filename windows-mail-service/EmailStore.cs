using Microsoft.Data.Sqlite;
using MimeKit.Utils;

namespace CoursePlanner.MailService;

internal sealed record CachedAttachment(string Name, string ContentType, byte[]? Data, string Status)
{
    public string Digest => Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(Data ?? Array.Empty<byte>()));
}

internal sealed record CachedEmail(
    string Uid,
    string Folder,
    string Subject,
    string Sender,
    string? ReceivedAt,
    string? BodyText,
    string Account = "legacy",
    uint UidValidity = 0,
    IReadOnlyList<CachedAttachment>? Attachments = null,
    string FetchStatus = "pending")
{
    public string CacheId => Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(
        System.Text.Encoding.UTF8.GetBytes(System.Text.Json.JsonSerializer.Serialize(
            new[] { Account, Folder, UidValidity.ToString(), Uid }))));
}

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
            CREATE TABLE IF NOT EXISTS emails_v2 (
                cache_id TEXT PRIMARY KEY NOT NULL,
                account TEXT NOT NULL,
                uidvalidity INTEGER NOT NULL,
                uid TEXT NOT NULL,
                folder TEXT NOT NULL,
                subject TEXT NOT NULL,
                sender TEXT NOT NULL,
                received_at TEXT,
                body_text TEXT,
                cached_at TEXT NOT NULL,
                UNIQUE(account, folder, uidvalidity, uid)
            );
            CREATE INDEX IF NOT EXISTS idx_emails_v2_account ON emails_v2(account, received_at);
            CREATE TABLE IF NOT EXISTS email_attachments (
                attachment_id TEXT PRIMARY KEY NOT NULL,
                email_id TEXT NOT NULL REFERENCES emails_v2(cache_id) ON DELETE CASCADE,
                filename TEXT NOT NULL,
                content_type TEXT NOT NULL,
                digest TEXT NOT NULL,
                status TEXT NOT NULL,
                data BLOB,
                UNIQUE(email_id, filename, digest)
            );
            CREATE INDEX IF NOT EXISTS idx_mail_attachments_email ON email_attachments(email_id);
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
        using var columns = connection.CreateCommand();
        columns.CommandText = "SELECT COUNT(*) FROM pragma_table_info('emails_v2') WHERE name='attachments_scanned'";
        if (Convert.ToInt32(columns.ExecuteScalar()) == 0)
        {
            using var alter = connection.CreateCommand();
            alter.CommandText = "ALTER TABLE emails_v2 ADD COLUMN attachments_scanned INTEGER NOT NULL DEFAULT 0";
            alter.ExecuteNonQuery();
        }
        columns.CommandText = "SELECT COUNT(*) FROM pragma_table_info('emails_v2') WHERE name='fetch_status'";
        if (Convert.ToInt32(columns.ExecuteScalar()) == 0)
        {
            using var alter = connection.CreateCommand();
            alter.CommandText = "ALTER TABLE emails_v2 ADD COLUMN fetch_status TEXT NOT NULL DEFAULT 'pending'";
            alter.ExecuteNonQuery();
        }
    }

    public int Count()
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = "SELECT COUNT(*) FROM emails_v2";
        return Convert.ToInt32(command.ExecuteScalar());
    }

    public int CountAttachments()
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = "SELECT COUNT(*) FROM email_attachments";
        return Convert.ToInt32(command.ExecuteScalar());
    }

    public int ClearAll()
    {
        using var connection = Open();
        using var transaction = connection.BeginTransaction();
        using var command = connection.CreateCommand();
        command.Transaction = transaction;
        command.CommandText = "DELETE FROM emails_v2; DELETE FROM emails;";
        var deleted = command.ExecuteNonQuery();
        transaction.Commit();
        return deleted;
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
            INSERT INTO emails_v2 (cache_id, account, uidvalidity, uid, folder, subject, sender, received_at, body_text, cached_at, attachments_scanned, fetch_status)
            VALUES ($id, $account, $validity, $uid, $folder, $subject, $sender, $received, $body, $cached, $scanned, $fetch_status)
            ON CONFLICT(cache_id) DO UPDATE SET
                folder = excluded.folder,
                subject = excluded.subject,
                sender = excluded.sender,
                received_at = excluded.received_at,
                body_text = COALESCE(excluded.body_text, emails_v2.body_text),
                attachments_scanned = MAX(emails_v2.attachments_scanned, excluded.attachments_scanned),
                fetch_status = CASE WHEN excluded.fetch_status='pending' THEN emails_v2.fetch_status ELSE excluded.fetch_status END;
            """;
        var id = command.Parameters.Add("$id", SqliteType.Text);
        var account = command.Parameters.Add("$account", SqliteType.Text);
        var validity = command.Parameters.Add("$validity", SqliteType.Integer);
        var uid = command.Parameters.Add("$uid", SqliteType.Text);
        var folder = command.Parameters.Add("$folder", SqliteType.Text);
        var subject = command.Parameters.Add("$subject", SqliteType.Text);
        var sender = command.Parameters.Add("$sender", SqliteType.Text);
        var received = command.Parameters.Add("$received", SqliteType.Text);
        var body = command.Parameters.Add("$body", SqliteType.Text);
        var cached = command.Parameters.Add("$cached", SqliteType.Text);
        var scanned = command.Parameters.Add("$scanned", SqliteType.Integer);
        var fetchStatus = command.Parameters.Add("$fetch_status", SqliteType.Text);
        var now = DateTimeOffset.UtcNow.ToString("o");
        foreach (var email in emails)
        {
            id.Value = email.CacheId;
            account.Value = email.Account;
            validity.Value = email.UidValidity;
            uid.Value = email.Uid;
            folder.Value = email.Folder;
            subject.Value = email.Subject;
            sender.Value = email.Sender;
            received.Value = (object?)email.ReceivedAt ?? DBNull.Value;
            body.Value = (object?)email.BodyText ?? DBNull.Value;
            cached.Value = now;
            scanned.Value = email.Attachments is null ? 0 : 1;
            fetchStatus.Value = email.FetchStatus;
            command.ExecuteNonQuery();
            if (email.Attachments is not null)
            {
                foreach (var attachment in email.Attachments.Take(11))
                {
                    var oversized = attachment.Data is { Length: > AttachmentExtractor.MaxAttachmentBytes };
                    var data = oversized ? null : attachment.Data;
                    using var insert = connection.CreateCommand();
                    insert.Transaction = transaction;
                    var hash = attachment.Digest;
                    var key = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(
                        System.Text.Json.JsonSerializer.Serialize(new[] { email.CacheId, attachment.Name, hash }))));
                    insert.CommandText = """
                        INSERT INTO email_attachments(attachment_id,email_id,filename,content_type,digest,status,data)
                        SELECT $id,$email,$name,$type,$digest,
                          CASE WHEN $data IS NOT NULL AND (SELECT COALESCE(SUM(length(data)),0) FROM email_attachments) + length($data) > 20971520 THEN 'cache_limit' ELSE $status END,
                          CASE WHEN $data IS NOT NULL AND (SELECT COALESCE(SUM(length(data)),0) FROM email_attachments) + length($data) > 20971520 THEN NULL ELSE $data END
                        WHERE true
                        ON CONFLICT(attachment_id) DO UPDATE SET
                          status=CASE WHEN email_attachments.status='cache_limit' THEN excluded.status ELSE email_attachments.status END,
                          data=COALESCE(email_attachments.data, excluded.data)
                        """;
                    insert.Parameters.AddWithValue("$id", key);
                    insert.Parameters.AddWithValue("$email", email.CacheId);
                    insert.Parameters.AddWithValue("$name", attachment.Name);
                    insert.Parameters.AddWithValue("$type", attachment.ContentType);
                    insert.Parameters.AddWithValue("$digest", hash);
                    insert.Parameters.AddWithValue("$status", oversized ? "size_limit" : attachment.Status);
                    insert.Parameters.AddWithValue("$data", (object?)data ?? DBNull.Value);
                    insert.ExecuteNonQuery();
                }
                // A cache quota failure is retryable after cleanup frees space.
                using var scan = connection.CreateCommand();
                scan.Transaction = transaction;
                scan.CommandText = "UPDATE emails_v2 SET attachments_scanned=0 WHERE cache_id=$email AND EXISTS (SELECT 1 FROM email_attachments WHERE email_id=$email AND status='cache_limit')";
                scan.Parameters.AddWithValue("$email", email.CacheId);
                scan.ExecuteNonQuery();
            }
        }
        transaction.Commit();
        return Count();
    }

    public List<CachedEmail> ListCached(string account, int limit)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT uid, folder, subject, sender, received_at, body_text, account, uidvalidity, fetch_status
            FROM emails_v2 WHERE account = $account ORDER BY received_at DESC LIMIT $limit
            """;
        command.Parameters.AddWithValue("$account", account);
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
                reader.IsDBNull(5) ? null : reader.GetString(5), reader.GetString(6), (uint)reader.GetInt64(7), null, reader.GetString(8)));
        }
        return result;
    }

    public CachedEmail? GetCached(string account, string uid)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT uid, folder, subject, sender, received_at, body_text, account, uidvalidity, fetch_status
            FROM emails_v2 WHERE cache_id = $uid AND account = $account
            """;
        command.Parameters.AddWithValue("$uid", uid);
        command.Parameters.AddWithValue("$account", account);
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
            reader.IsDBNull(5) ? null : reader.GetString(5), reader.GetString(6), (uint)reader.GetInt64(7), null, reader.GetString(8));
    }

    /// Repair subjects cached by older builds that did not register legacy code
    /// pages. Raw RFC 2047 encoded words are decoded in place; already decoded
    /// subjects are left untouched.
    public void RepairSubjects()
    {
        using var connection = Open();
        using var select = connection.CreateCommand();
        select.CommandText = "SELECT cache_id, subject FROM emails_v2 WHERE subject LIKE '%=?%'";
        var repairs = new List<(string Id, string Subject)>();
        using (var reader = select.ExecuteReader())
        {
            while (reader.Read())
            {
                var subject = reader.GetString(1);
                string decoded;
                try { decoded = Rfc2047.DecodeText(System.Text.Encoding.UTF8.GetBytes(subject)); }
                catch { continue; }
                if (!string.Equals(decoded, subject, StringComparison.Ordinal))
                    repairs.Add((reader.GetString(0), decoded));
            }
        }
        foreach (var (id, subject) in repairs)
        {
            using var update = connection.CreateCommand();
            update.CommandText = "UPDATE emails_v2 SET subject = $subject WHERE cache_id = $id";
            update.Parameters.AddWithValue("$subject", subject);
            update.Parameters.AddWithValue("$id", id);
            update.ExecuteNonQuery();
        }
    }

    public Dictionary<string, bool> CacheStates(string account, string folder, uint validity)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = "SELECT cache_id, (body_text IS NOT NULL AND attachments_scanned=1 AND subject NOT LIKE '%=?%') OR fetch_status='message_size_limit' FROM emails_v2 WHERE account = $account AND folder = $folder AND uidvalidity = $validity";
        command.Parameters.AddWithValue("$account", account);
        command.Parameters.AddWithValue("$folder", folder);
        command.Parameters.AddWithValue("$validity", validity);
        var result = new Dictionary<string, bool>();
        using var reader = command.ExecuteReader();
        while (reader.Read()) result[reader.GetString(0)] = reader.GetBoolean(1);
        return result;
    }

    public List<(string Id, string Name, string ContentType, string Status, long Size)> ListAttachments(string account, string emailId)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT a.attachment_id,a.filename,a.content_type,a.status,COALESCE(length(a.data),0)
            FROM email_attachments a JOIN emails_v2 e ON e.cache_id=a.email_id
            WHERE e.account=$account AND e.cache_id=$email ORDER BY a.filename,a.attachment_id
            """;
        command.Parameters.AddWithValue("$account", account);
        command.Parameters.AddWithValue("$email", emailId);
        using var reader = command.ExecuteReader();
        var result = new List<(string, string, string, string, long)>();
        while (reader.Read()) result.Add((reader.GetString(0),reader.GetString(1),reader.GetString(2),reader.GetString(3),reader.GetInt64(4)));
        return result;
    }

    public byte[]? ReadPdfAttachment(string account, string emailId, string attachmentId)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT a.data FROM email_attachments a JOIN emails_v2 e ON e.cache_id=a.email_id
            WHERE e.account=$account AND e.cache_id=$email AND a.attachment_id=$id AND a.status='cached'
              AND (lower(a.content_type)='application/pdf' OR lower(a.filename) LIKE '%.pdf')
            """;
        command.Parameters.AddWithValue("$account", account);
        command.Parameters.AddWithValue("$email", emailId);
        command.Parameters.AddWithValue("$id", attachmentId);
        var data = command.ExecuteScalar() as byte[];
        return data is { Length: >= 5 and <= 2097152 } && data.AsSpan(0, 5).SequenceEqual("%PDF-"u8) ? data : null;
    }

    public int DeleteOlderThan(int days)
    {
        var cutoff = DateTimeOffset.UtcNow.AddDays(-days).ToString("o");
        using var connection = Open();
        using var command = connection.CreateCommand();
        // Use SQLite date conversion so offsets compare by instant; malformed or missing
        // message dates fall back to the original cache time rather than living forever.
        command.CommandText = "DELETE FROM emails WHERE COALESCE(julianday(received_at), julianday(cached_at)) < julianday($cutoff); DELETE FROM emails_v2 WHERE COALESCE(julianday(received_at), julianday(cached_at)) < julianday($cutoff)";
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
        using var pragma = connection.CreateCommand();
        pragma.CommandText = "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000";
        pragma.ExecuteNonQuery();
        return connection;
    }
}
