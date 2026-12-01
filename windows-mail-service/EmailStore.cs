using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Microsoft.Data.Sqlite;
using MimeKit.Utils;

namespace CoursePlanner.MailService;

internal sealed record CachedAttachment(string Name, string ContentType, byte[]? Data, string Status, string? ContentId = null)
{
    private string? _digest;
    public string Digest => _digest ??= Convert.ToHexString(SHA256.HashData(Data ?? Array.Empty<byte>()));
}

internal sealed record CachedEmailSummary(
    string CacheId,
    string Folder,
    string Subject,
    string Sender,
    string? ReceivedAt,
    bool HasBody,
    string FetchStatus);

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
    string FetchStatus = "pending",
    string? BodyHtml = null)
{
    private string? _cacheId;
    public string CacheId => _cacheId ??= ComputeCacheId(Account, Folder, UidValidity, Uid);

    public static string ComputeCacheId(string account, string folder, uint uidValidity, string uid) =>
        Convert.ToHexString(SHA256.HashData(
            Encoding.UTF8.GetBytes(JsonSerializer.Serialize(new[] { account, folder, uidValidity.ToString(), uid }))));
}

internal sealed class EmailStore
{
    private const int CurrentSchemaVersion = 2;
    private const long AttachmentQuotaBytes = 20L * 1024 * 1024;
    private readonly string _connectionString;

    public EmailStore(string path)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        _connectionString = new SqliteConnectionStringBuilder
        {
            DataSource = path,
            Mode = SqliteOpenMode.ReadWriteCreate,
            Cache = SqliteCacheMode.Default,
            ForeignKeys = true,
            DefaultTimeout = 5,
        }.ToString();
    }

    public void Initialize()
    {
        using var connection = Open();
        using var pragma = connection.CreateCommand();
        pragma.CommandText = "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;";
        pragma.ExecuteNonQuery();

        using var versionCmd = connection.CreateCommand();
        versionCmd.CommandText = "PRAGMA user_version;";
        var schemaVersion = Convert.ToInt32(versionCmd.ExecuteScalar());
        if (schemaVersion >= CurrentSchemaVersion)
        {
            return;
        }

        using var command = connection.CreateCommand();
        command.CommandText = """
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
                body_html TEXT,
                cached_at TEXT NOT NULL,
                attachments_scanned INTEGER NOT NULL DEFAULT 0,
                fetch_status TEXT NOT NULL DEFAULT 'pending',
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
                content_id TEXT,
                UNIQUE(email_id, filename, digest)
            );
            CREATE INDEX IF NOT EXISTS idx_mail_attachments_email ON email_attachments(email_id);
            CREATE TABLE IF NOT EXISTS mail_meta (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            );
            """;
        command.ExecuteNonQuery();

        EnsureColumn(connection, "emails", "body_text", "TEXT");
        EnsureColumn(connection, "emails_v2", "attachments_scanned", "INTEGER NOT NULL DEFAULT 0");
        EnsureColumn(connection, "emails_v2", "fetch_status", "TEXT NOT NULL DEFAULT 'pending'");
        EnsureColumn(connection, "emails_v2", "body_html", "TEXT");
        EnsureColumn(connection, "email_attachments", "content_id", "TEXT");

        using var setVersion = connection.CreateCommand();
        setVersion.CommandText = $"PRAGMA user_version = {CurrentSchemaVersion};";
        setVersion.ExecuteNonQuery();
    }

    private static void EnsureColumn(SqliteConnection connection, string table, string column, string definition)
    {
        using var check = connection.CreateCommand();
        check.CommandText = $"SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name=$col";
        check.Parameters.AddWithValue("$col", column);
        if (Convert.ToInt32(check.ExecuteScalar()) == 0)
        {
            using var alter = connection.CreateCommand();
            alter.CommandText = $"ALTER TABLE {table} ADD COLUMN {column} {definition}";
            alter.ExecuteNonQuery();
        }
    }

    public int Count()
    {
        using var connection = Open();
        return CountOnConnection(connection);
    }

    private static int CountOnConnection(SqliteConnection connection)
    {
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

        using var emailCmd = connection.CreateCommand();
        emailCmd.Transaction = transaction;
        emailCmd.CommandText = """
            INSERT INTO emails_v2 (cache_id, account, uidvalidity, uid, folder, subject, sender, received_at, body_text, body_html, cached_at, attachments_scanned, fetch_status)
            VALUES ($id, $account, $validity, $uid, $folder, $subject, $sender, $received, $body, $html, $cached, $scanned, $fetch_status)
            ON CONFLICT(cache_id) DO UPDATE SET
                folder = excluded.folder,
                subject = excluded.subject,
                sender = excluded.sender,
                received_at = excluded.received_at,
                body_text = COALESCE(excluded.body_text, emails_v2.body_text),
                body_html = COALESCE(excluded.body_html, emails_v2.body_html),
                attachments_scanned = MAX(emails_v2.attachments_scanned, excluded.attachments_scanned),
                fetch_status = CASE WHEN excluded.fetch_status='pending' THEN emails_v2.fetch_status ELSE excluded.fetch_status END;
            """;
        var idParam = emailCmd.Parameters.Add("$id", SqliteType.Text);
        var accountParam = emailCmd.Parameters.Add("$account", SqliteType.Text);
        var validityParam = emailCmd.Parameters.Add("$validity", SqliteType.Integer);
        var uidParam = emailCmd.Parameters.Add("$uid", SqliteType.Text);
        var folderParam = emailCmd.Parameters.Add("$folder", SqliteType.Text);
        var subjectParam = emailCmd.Parameters.Add("$subject", SqliteType.Text);
        var senderParam = emailCmd.Parameters.Add("$sender", SqliteType.Text);
        var receivedParam = emailCmd.Parameters.Add("$received", SqliteType.Text);
        var bodyParam = emailCmd.Parameters.Add("$body", SqliteType.Text);
        var htmlParam = emailCmd.Parameters.Add("$html", SqliteType.Text);
        var cachedParam = emailCmd.Parameters.Add("$cached", SqliteType.Text);
        var scannedParam = emailCmd.Parameters.Add("$scanned", SqliteType.Integer);
        var fetchStatusParam = emailCmd.Parameters.Add("$fetch_status", SqliteType.Text);

        // Query total cached attachment bytes once per transaction instead of twice per attachment row.
        long totalAttachmentBytes;
        using (var sumCmd = connection.CreateCommand())
        {
            sumCmd.Transaction = transaction;
            sumCmd.CommandText = "SELECT COALESCE(SUM(length(data)), 0) FROM email_attachments";
            totalAttachmentBytes = Convert.ToInt64(sumCmd.ExecuteScalar());
        }

        using var existingAttCmd = connection.CreateCommand();
        existingAttCmd.Transaction = transaction;
        existingAttCmd.CommandText = "SELECT COALESCE(length(data), 0) FROM email_attachments WHERE attachment_id = $id";
        var existingAttId = existingAttCmd.Parameters.Add("$id", SqliteType.Text);

        using var insertAttCmd = connection.CreateCommand();
        insertAttCmd.Transaction = transaction;
        insertAttCmd.CommandText = """
            INSERT INTO email_attachments(attachment_id,email_id,filename,content_type,digest,status,data,content_id)
            VALUES ($id,$email,$name,$type,$digest,$status,$data,$content_id)
            ON CONFLICT(attachment_id) DO UPDATE SET
              status=CASE WHEN email_attachments.status='cache_limit' THEN excluded.status ELSE email_attachments.status END,
              data=COALESCE(email_attachments.data, excluded.data),
              content_id=COALESCE(email_attachments.content_id, excluded.content_id)
            """;
        var attIdParam = insertAttCmd.Parameters.Add("$id", SqliteType.Text);
        var attEmailParam = insertAttCmd.Parameters.Add("$email", SqliteType.Text);
        var attNameParam = insertAttCmd.Parameters.Add("$name", SqliteType.Text);
        var attTypeParam = insertAttCmd.Parameters.Add("$type", SqliteType.Text);
        var attDigestParam = insertAttCmd.Parameters.Add("$digest", SqliteType.Text);
        var attStatusParam = insertAttCmd.Parameters.Add("$status", SqliteType.Text);
        var attDataParam = insertAttCmd.Parameters.Add("$data", SqliteType.Blob);
        var attCidParam = insertAttCmd.Parameters.Add("$content_id", SqliteType.Text);

        using var markUnscannedCmd = connection.CreateCommand();
        markUnscannedCmd.Transaction = transaction;
        markUnscannedCmd.CommandText = "UPDATE emails_v2 SET attachments_scanned=0 WHERE cache_id=$email";
        var unscannedEmailParam = markUnscannedCmd.Parameters.Add("$email", SqliteType.Text);

        var now = DateTimeOffset.UtcNow.ToString("o");
        foreach (var email in emails)
        {
            var cacheId = email.CacheId;
            idParam.Value = cacheId;
            accountParam.Value = email.Account;
            validityParam.Value = email.UidValidity;
            uidParam.Value = email.Uid;
            folderParam.Value = email.Folder;
            subjectParam.Value = email.Subject;
            senderParam.Value = email.Sender;
            receivedParam.Value = (object?)email.ReceivedAt ?? DBNull.Value;
            bodyParam.Value = (object?)email.BodyText ?? DBNull.Value;
            htmlParam.Value = (object?)email.BodyHtml ?? DBNull.Value;
            cachedParam.Value = now;
            scannedParam.Value = email.Attachments is null ? 0 : 1;
            fetchStatusParam.Value = email.FetchStatus;
            emailCmd.ExecuteNonQuery();

            if (email.Attachments is not null)
            {
                var hitCacheLimit = false;
                foreach (var attachment in email.Attachments.Take(AttachmentExtractor.MaxTotalExtractedParts))
                {
                    var oversized = attachment.Data is { Length: > AttachmentExtractor.MaxAttachmentBytes };
                    var candidateData = oversized ? null : attachment.Data;
                    var hash = attachment.Digest;
                    var key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(
                        JsonSerializer.Serialize(new[] { cacheId, attachment.Name, hash }))));

                    string status;
                    byte[]? dataToStore;
                    if (oversized)
                    {
                        status = "size_limit";
                        dataToStore = null;
                    }
                    else if (candidateData is not null)
                    {
                        existingAttId.Value = key;
                        var existingLenObj = existingAttCmd.ExecuteScalar();
                        var alreadyStoredBytes = existingLenObj is null or DBNull ? 0L : Convert.ToInt64(existingLenObj);
                        if (alreadyStoredBytes > 0)
                        {
                            // Already cached with data; no additional quota needed.
                            status = attachment.Status;
                            dataToStore = candidateData;
                        }
                        else if (totalAttachmentBytes + candidateData.Length > AttachmentQuotaBytes)
                        {
                            status = "cache_limit";
                            dataToStore = null;
                            hitCacheLimit = true;
                        }
                        else
                        {
                            status = attachment.Status;
                            dataToStore = candidateData;
                            totalAttachmentBytes += candidateData.Length;
                        }
                    }
                    else
                    {
                        status = attachment.Status;
                        dataToStore = null;
                        if (status == "cache_limit") hitCacheLimit = true;
                    }

                    attIdParam.Value = key;
                    attEmailParam.Value = cacheId;
                    attNameParam.Value = attachment.Name;
                    attTypeParam.Value = attachment.ContentType;
                    attDigestParam.Value = hash;
                    attStatusParam.Value = status;
                    attDataParam.Value = (object?)dataToStore ?? DBNull.Value;
                    attCidParam.Value = (object?)attachment.ContentId ?? DBNull.Value;
                    insertAttCmd.ExecuteNonQuery();
                }

                // A cache quota failure is retryable after cleanup frees space.
                if (hitCacheLimit)
                {
                    unscannedEmailParam.Value = cacheId;
                    markUnscannedCmd.ExecuteNonQuery();
                }
            }
        }
        transaction.Commit();
        return CountOnConnection(connection);
    }

    public List<CachedEmailSummary> ListCachedSummaries(string account, int limit)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT cache_id, folder, subject, sender, received_at,
                   (length(trim(COALESCE(body_text, ''))) > 0 OR length(trim(COALESCE(body_html, ''))) > 0),
                   fetch_status
            FROM emails_v2
            WHERE account = $account
            ORDER BY received_at DESC
            LIMIT $limit
            """;
        command.Parameters.AddWithValue("$account", account);
        command.Parameters.AddWithValue("$limit", limit);
        var result = new List<CachedEmailSummary>();
        using var reader = command.ExecuteReader();
        while (reader.Read())
        {
            result.Add(new CachedEmailSummary(
                reader.GetString(0),
                reader.GetString(1),
                reader.GetString(2),
                reader.GetString(3),
                reader.IsDBNull(4) ? null : reader.GetString(4),
                reader.GetBoolean(5),
                reader.GetString(6)));
        }
        return result;
    }

    public List<CachedEmail> ListCached(string account, int limit)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT uid, folder, subject, sender, received_at, body_text, account, uidvalidity, fetch_status, body_html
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
                reader.IsDBNull(5) ? null : reader.GetString(5),
                reader.GetString(6),
                (uint)reader.GetInt64(7),
                null,
                reader.GetString(8),
                reader.IsDBNull(9) ? null : reader.GetString(9)));
        }
        return result;
    }

    public CachedEmail? GetCached(string account, string uid)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT uid, folder, subject, sender, received_at, body_text, account, uidvalidity, fetch_status, body_html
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
            reader.IsDBNull(5) ? null : reader.GetString(5),
            reader.GetString(6),
            (uint)reader.GetInt64(7),
            null,
            reader.GetString(8),
            reader.IsDBNull(9) ? null : reader.GetString(9));
    }

    public List<CachedAttachment> ReadCachedImages(string account, string emailId)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT a.filename, a.content_type, a.data, a.status, a.content_id
            FROM email_attachments a JOIN emails_v2 e ON e.cache_id=a.email_id
            WHERE e.account=$account AND e.cache_id=$email
              AND a.data IS NOT NULL AND lower(a.content_type) LIKE 'image/%'
            ORDER BY a.filename, a.attachment_id
            """;
        command.Parameters.AddWithValue("$account", account);
        command.Parameters.AddWithValue("$email", emailId);
        var result = new List<CachedAttachment>();
        using var reader = command.ExecuteReader();
        while (reader.Read())
        {
            var data = reader.IsDBNull(2) ? null : (byte[])reader[2];
            result.Add(new CachedAttachment(
                reader.GetString(0),
                reader.GetString(1),
                data,
                reader.GetString(3),
                reader.IsDBNull(4) ? null : reader.GetString(4)));
        }
        return result;
    }

    public List<CachedAttachment> ReadCachedAttachments(string account, string emailId)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT a.filename, a.content_type, a.data, a.status, a.content_id
            FROM email_attachments a JOIN emails_v2 e ON e.cache_id=a.email_id
            WHERE e.account=$account AND e.cache_id=$email ORDER BY a.filename, a.attachment_id
            """;
        command.Parameters.AddWithValue("$account", account);
        command.Parameters.AddWithValue("$email", emailId);
        var result = new List<CachedAttachment>();
        using var reader = command.ExecuteReader();
        while (reader.Read())
        {
            var data = reader.IsDBNull(2) ? null : (byte[])reader[2];
            result.Add(new CachedAttachment(
                reader.GetString(0),
                reader.GetString(1),
                data,
                reader.GetString(3),
                reader.IsDBNull(4) ? null : reader.GetString(4)));
        }
        return result;
    }

    public int PruneStaleUidValidity(string account, string folder, uint currentValidity)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = "DELETE FROM emails_v2 WHERE account = $account AND folder = $folder AND uidvalidity != $validity";
        command.Parameters.AddWithValue("$account", account);
        command.Parameters.AddWithValue("$folder", folder);
        command.Parameters.AddWithValue("$validity", currentValidity);
        return command.ExecuteNonQuery();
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
                try { decoded = Rfc2047.DecodeText(Encoding.UTF8.GetBytes(subject)); }
                catch { continue; }
                if (!string.Equals(decoded, subject, StringComparison.Ordinal))
                    repairs.Add((reader.GetString(0), decoded));
            }
        }
        if (repairs.Count == 0) return;

        using var transaction = connection.BeginTransaction();
        using var update = connection.CreateCommand();
        update.Transaction = transaction;
        update.CommandText = "UPDATE emails_v2 SET subject = $subject WHERE cache_id = $id";
        var subjectParam = update.Parameters.Add("$subject", SqliteType.Text);
        var idParam = update.Parameters.Add("$id", SqliteType.Text);
        foreach (var (id, subject) in repairs)
        {
            subjectParam.Value = subject;
            idParam.Value = id;
            update.ExecuteNonQuery();
        }
        transaction.Commit();
    }

    public Dictionary<string, bool> CacheStates(string account, string folder, uint validity)
    {
        using var connection = Open();
        using var command = connection.CreateCommand();
        command.CommandText = """
            SELECT cache_id,
                   (body_text IS NOT NULL AND body_html IS NOT NULL AND attachments_scanned=1)
                   OR fetch_status='message_size_limit'
            FROM emails_v2
            WHERE account = $account AND folder = $folder AND uidvalidity = $validity
            """;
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
        while (reader.Read()) result.Add((reader.GetString(0), reader.GetString(1), reader.GetString(2), reader.GetString(3), reader.GetInt64(4)));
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
        using var transaction = connection.BeginTransaction();
        using var command = connection.CreateCommand();
        command.Transaction = transaction;
        // Use SQLite date conversion so offsets compare by instant; malformed or missing
        // message dates fall back to the original cache time rather than living forever.
        command.CommandText = """
            DELETE FROM emails WHERE COALESCE(julianday(received_at), julianday(cached_at)) < julianday($cutoff);
            DELETE FROM emails_v2 WHERE COALESCE(julianday(received_at), julianday(cached_at)) < julianday($cutoff);
            """;
        command.Parameters.AddWithValue("$cutoff", cutoff);
        var deleted = command.ExecuteNonQuery();
        transaction.Commit();
        return deleted;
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
        try
        {
            connection.Open();
            return connection;
        }
        catch
        {
            connection.Dispose();
            throw;
        }
    }
}
