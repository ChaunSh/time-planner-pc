using CoursePlanner.MailService;
using Microsoft.Data.Sqlite;
using MimeKit;

var directory = Path.Combine(Path.GetTempPath(), "course-planner-mail-test-" + Guid.NewGuid());
Directory.CreateDirectory(directory);
try
{
    var priorPath = Path.Combine(directory, "prior-v2.db");
    var prior = new CachedEmail("7", "Inbox", "old", "", null, "preserved", "prior", 3);
    using (var legacyV2 = new SqliteConnection($"Data Source={priorPath}"))
    {
        legacyV2.Open();
        using var cmd = legacyV2.CreateCommand();
        cmd.CommandText = """
            CREATE TABLE emails_v2 (cache_id TEXT PRIMARY KEY NOT NULL, account TEXT NOT NULL,
              uidvalidity INTEGER NOT NULL, uid TEXT NOT NULL, folder TEXT NOT NULL, subject TEXT NOT NULL,
              sender TEXT NOT NULL, received_at TEXT, body_text TEXT, cached_at TEXT NOT NULL,
              UNIQUE(account,folder,uidvalidity,uid));
            INSERT INTO emails_v2 VALUES ($id,'prior',3,'7','Inbox','old','',NULL,'preserved',$now);
            """;
        cmd.Parameters.AddWithValue("$id", prior.CacheId);
        cmd.Parameters.AddWithValue("$now", DateTimeOffset.UtcNow.ToString("o"));
        cmd.ExecuteNonQuery();
    }
    var upgraded = new EmailStore(priorPath);
    upgraded.Initialize();
    upgraded.Initialize();
    if (upgraded.GetCached("prior", prior.CacheId)?.BodyText != "preserved"
        || upgraded.CacheStates("prior", "Inbox", 3)[prior.CacheId])
        throw new Exception("Existing mail migration lost data or marked an unscanned message complete");
    var path = Path.Combine(directory, "mail.db");
    // A previous-version cache has no reliable account or UIDVALIDITY. Preserve
    // it in place, rather than assigning it to the next signed-in account.
    using (var legacy = new SqliteConnection($"Data Source={path}"))
    {
        legacy.Open();
        using var cmd = legacy.CreateCommand();
        cmd.CommandText = """
            CREATE TABLE emails (uid TEXT PRIMARY KEY NOT NULL, folder TEXT NOT NULL,
                subject TEXT NOT NULL, sender TEXT NOT NULL, received_at TEXT,
                body_text TEXT, cached_at TEXT NOT NULL);
            INSERT INTO emails VALUES ('legacy-id', 'Inbox', 'legacy', '', NULL, 'old body', $now);
            """;
        cmd.Parameters.AddWithValue("$now", DateTimeOffset.UtcNow.ToString("o"));
        cmd.ExecuteNonQuery();
    }
    var store = new EmailStore(path);
    store.Initialize();
    using (var legacy = new SqliteConnection($"Data Source={path}"))
    {
        legacy.Open();
        using var cmd = legacy.CreateCommand();
        cmd.CommandText = "SELECT body_text FROM emails WHERE uid = 'legacy-id'";
        if ((string?)cmd.ExecuteScalar() != "old body" || store.Count() != 0)
            throw new Exception("Legacy cache was lost or assigned to an account");
    }
    var now = DateTimeOffset.UtcNow;
    store.Upsert(new[] {
        new CachedEmail("old", "Inbox", "", "", now.AddDays(-40).ToOffset(TimeSpan.FromHours(8)).ToString("o"), "old"),
        new CachedEmail("missing", "Inbox", "", "", null, "old"),
        new CachedEmail("recent", "Inbox", "", "", now.AddDays(-1).ToString("o"), "keep"),
    });
    using (var db = new SqliteConnection($"Data Source={path}"))
    {
        db.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = "UPDATE emails_v2 SET cached_at = $date WHERE uid = 'missing'";
        cmd.Parameters.AddWithValue("$date", now.AddDays(-40).ToString("o"));
        cmd.ExecuteNonQuery();
    }
    store.Upsert(new[] { new CachedEmail("missing", "Inbox", "", "", null, null),
                         new CachedEmail("recent", "Inbox", "", "", now.AddDays(-1).ToString("o"), null) });
    if (store.GetCached("legacy", new CachedEmail("recent", "Inbox", "", "", null, null).CacheId)?.BodyText != "keep") throw new Exception("Failed fetch erased a cached body");
    if (store.DeleteOlderThan(30) != 2 || store.Count() != 1 || store.GetCached("legacy", new CachedEmail("recent", "Inbox", "", "", null, null).CacheId) is null)
        throw new Exception("Retention did not preserve only the recent message");
    var one = new CachedEmail("42", "Inbox", "A", "", null, "body A", "account-a", 1, null, "downloaded", "");
    var two = new CachedEmail("42", "Inbox", "B", "", null, "body B", "account-b", 1, null, "downloaded", "");
    var reset = new CachedEmail("42", "Inbox", "C", "", null, "body C", "account-a", 2, null, "downloaded", "");
    store.Upsert(new[] { one, two, reset });
    if (store.GetCached("account-a", two.CacheId) != null ||
        store.GetCached("account-a", one.CacheId)?.BodyText != "body A" ||
        store.GetCached("account-a", reset.CacheId)?.BodyText != "body C" ||
        store.ListCached("account-b", 10).Count != 1)
        throw new Exception("Mailbox identity isolation failed");
    var large = new CachedEmail("999", "Inbox", "large", "", now.ToString("o"), null, "account-a", 1, null, "message_size_limit");
    store.Upsert(new[] { large });
    if (!store.CacheStates("account-a", "Inbox", 1)[large.CacheId] || store.GetCached("account-a", large.CacheId)?.FetchStatus != "message_size_limit")
        throw new Exception("Oversized messages must be reported without endlessly occupying the retry batch");
    var pdf = System.Text.Encoding.ASCII.GetBytes("%PDF-1.4\nexample");
    var message = new MimeMessage();
    var builder = new BodyBuilder { TextBody = "body" };
    builder.Attachments.Add("../unsafe.pdf", pdf, ContentType.Parse("application/pdf"));
    builder.Attachments.Add("huge.bin", new byte[AttachmentExtractor.MaxAttachmentBytes + 1]);
    message.Body = builder.ToMessageBody();
    var extracted = AttachmentExtractor.Extract(message);
    if (extracted.Count != 2 || extracted[0].Name.Contains('/') || extracted[0].Status != "cached" || extracted[1].Status != "size_limit")
        throw new Exception("Attachment sanitization or size bound failed");
    var mail = one with { Attachments = extracted };
    store.Upsert(new[] { mail, mail });
    var attachments = store.ListAttachments("account-a", mail.CacheId);
    if (attachments.Count != 2 || store.ListAttachments("account-b", mail.CacheId).Count != 0)
        throw new Exception("Attachment deduplication or account isolation failed");
    var pdfId = attachments.Single(item => item.Status == "cached").Id;
    if (!(store.ReadPdfAttachment("account-a", mail.CacheId, pdfId) ?? []).SequenceEqual(pdf)
        || store.ReadPdfAttachment("account-b", mail.CacheId, pdfId) is not null)
        throw new Exception("Controlled PDF access failed");
    if (!store.CacheStates("account-a", "Inbox", 1)[mail.CacheId]) throw new Exception("Successful scan not marked complete");
    var failed = new CachedEmail("43", "Inbox", "", "", now.ToString("o"), null, "account-a", 1);
    store.Upsert(new[] { failed });
    if (store.CacheStates("account-a", "Inbox", 1)[failed.CacheId]) throw new Exception("Failed scan was marked complete");
    var block = new byte[AttachmentExtractor.MaxAttachmentBytes];
    var bulk = new CachedEmail("44", "Inbox", "", "", now.AddDays(-40).ToString("o"), "body", "account-a", 1,
        Enumerable.Range(0, 10).Select(i => new CachedAttachment($"{i}.bin", "application/octet-stream", block, "cached")).ToArray());
    store.Upsert(new[] { bulk });
    var limited = new CachedEmail("45", "Inbox", "", "", now.ToString("o"), "body", "account-a", 1,
        new[] { new CachedAttachment("pending.bin", "application/octet-stream", block, "cached") }, "downloaded", "");
    store.Upsert(new[] { limited });
    if (store.ListAttachments("account-a", limited.CacheId).Single().Status != "cache_limit"
        || store.CacheStates("account-a", "Inbox", 1)[limited.CacheId])
        throw new Exception("Quota failure was incorrectly marked complete");
    store.DeleteOlderThan(30);
    if (store.ListAttachments("account-a", bulk.CacheId).Count != 0) throw new Exception("Expired attachments were not removed");
    store.Upsert(new[] { limited });
    if (store.ListAttachments("account-a", limited.CacheId).Single().Status != "cached"
        || !store.CacheStates("account-a", "Inbox", 1)[limited.CacheId])
        throw new Exception("Quota-limited attachment was not retried after cleanup");
    var candidates = Enumerable.Range(1, 150).Select(i => ((uint)i, false, false));
    var batch = MailBatch.Select(candidates, 100);
    if (batch.Count != 100 || batch[0] != 150 || batch[^1] != 51)
        throw new Exception("Older entries can starve newer mail");
    var retries = MailBatch.Select(new[] { (100u, true, false), (1u, false, false), (101u, true, true) }, 1);
    if (retries.Single() != 1) throw new Exception("Body retry starved new mail");
    var expectedCleared = store.Count() + 1; // Includes the preserved legacy entry.
    if (store.ClearAll() != expectedCleared || store.Count() != 0) throw new Exception("Clear cache failed");
    using (var check = new SqliteConnection($"Data Source={path}"))
    {
        check.Open();
        using var cmd = check.CreateCommand();
        cmd.CommandText = "SELECT COUNT(*) FROM emails";
        if (Convert.ToInt32(cmd.ExecuteScalar()) != 0) throw new Exception("Legacy cache remains");
    }
    store.ClearAll();
    if (store.ListAttachments("account-a", mail.CacheId).Count != 0 || store.ReadPdfAttachment("account-a", mail.CacheId, pdfId) is not null)
        throw new Exception("Cache cleanup did not delete attachments");
    Console.WriteLine("Mail retention, identity, batching and attachment checks passed");
}
finally
{
    SqliteConnection.ClearAllPools();
    Directory.Delete(directory, recursive: true);
}
