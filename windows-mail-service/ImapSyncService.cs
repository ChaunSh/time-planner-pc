using System.Text;
using System.Text.Json.Nodes;
using MailKit;
using MailKit.Net.Imap;
using MailKit.Search;
using MailKit.Security;
using MimeKit;
using MimeKit.Utils;

namespace CoursePlanner.MailService;

internal readonly record struct SyncStatusSnapshot(bool InProgress, DateTimeOffset? NextSyncAt);

internal sealed class ImapSyncService
{
    private const int ImapTimeoutMs = 30_000;
    private const int PersistBatchSize = 10;

    private readonly EmailStore _store;
    private readonly SettingsStore _settingsStore;
    private readonly AuthService _authService;
    private readonly SemaphoreSlim _syncGate = new(1, 1);
    private readonly SemaphoreSlim _scheduleWake = new(0, 1);
    private readonly object _stateSync = new();

    private bool _syncInProgress;
    private DateTimeOffset? _nextSyncAt;

    public ImapSyncService(EmailStore store, SettingsStore settingsStore, AuthService authService)
    {
        _store = store;
        _settingsStore = settingsStore;
        _authService = authService;
    }

    public SyncStatusSnapshot GetStatusSnapshot()
    {
        lock (_stateSync)
        {
            return new SyncStatusSnapshot(_syncInProgress, _nextSyncAt);
        }
    }

    public JsonNode GetSyncStatus()
    {
        var settings = _settingsStore.Load();
        var snapshot = GetStatusSnapshot();
        return new JsonObject
        {
            ["intervalMinutes"] = settings.SyncIntervalMinutes,
            ["lastSyncAt"] = _store.GetMeta("last_sync_at"),
            ["nextSyncAt"] = snapshot.NextSyncAt?.ToString("o"),
            ["inProgress"] = snapshot.InProgress,
            ["configured"] = settings.HasAuthConfig,
        };
    }

    public JsonNode SetSyncInterval(int intervalMinutes)
    {
        if (intervalMinutes is < 1 or > 1440)
        {
            throw new ArgumentException("Sync interval must be between 1 and 1440 minutes");
        }
        _settingsStore.Update(s => s.SyncIntervalMinutes = intervalMinutes);
        lock (_stateSync)
        {
            _nextSyncAt = DateTimeOffset.UtcNow.AddMinutes(intervalMinutes);
        }
        // Wake the background scheduler so shorter intervals take effect immediately.
        if (_scheduleWake.CurrentCount == 0)
        {
            try { _scheduleWake.Release(); } catch (SemaphoreFullException) { }
        }
        return GetSyncStatus();
    }

    public async Task<JsonNode> RunUnderSyncGateAsync(Func<Task<JsonNode>> operation, CancellationToken cancellationToken)
    {
        await _syncGate.WaitAsync(cancellationToken);
        try { return await operation(); }
        finally { _syncGate.Release(); }
    }

    public async Task<JsonNode> ClearCacheAsync(CancellationToken cancellationToken)
    {
        await _syncGate.WaitAsync(cancellationToken);
        try
        {
            var attachmentsBefore = _store.CountAttachments();
            var deletedEmails = _store.ClearAll();
            EmailPdfRenderer.CleanupTempDirectory();
            return new JsonObject
            {
                ["deletedEmails"] = deletedEmails,
                ["deletedAttachments"] = attachmentsBefore,
            };
        }
        finally { _syncGate.Release(); }
    }

    public async Task<JsonNode> CleanupAsync(MailSettings settings, CancellationToken cancellationToken)
    {
        await _syncGate.WaitAsync(cancellationToken);
        try
        {
            var attachmentsBefore = _store.CountAttachments();
            var deletedEmails = _store.DeleteOlderThan(settings.EmailRetentionDays);
            var cleanedAt = DateTimeOffset.UtcNow.ToString("o");
            _store.SetMeta("last_cleanup_at", cleanedAt);
            EmailPdfRenderer.CleanupTempDirectory();
            return new JsonObject
            {
                ["deletedEmails"] = deletedEmails,
                ["deletedAttachments"] = attachmentsBefore - _store.CountAttachments(),
                ["deletedRawAiRecords"] = 0,
                ["cleanedAt"] = cleanedAt,
                ["remainingEmails"] = _store.Count(),
            };
        }
        finally { _syncGate.Release(); }
    }

    public async Task<JsonNode> SyncNowAsync(CancellationToken cancellationToken)
    {
        await _syncGate.WaitAsync(cancellationToken);
        lock (_stateSync) { _syncInProgress = true; }
        try
        {
            return await SyncNowCoreAsync(cancellationToken);
        }
        finally
        {
            lock (_stateSync) { _syncInProgress = false; }
            _syncGate.Release();
        }
    }

    public async Task BackgroundLoopAsync(CancellationToken token)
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
            var settings = _settingsStore.Load();
            lock (_stateSync)
            {
                _nextSyncAt = DateTimeOffset.UtcNow.AddMinutes(settings.SyncIntervalMinutes);
            }
            try
            {
                // Retention is independent of authentication and network availability.
                if (settings.AutomaticCleanup)
                {
                    var lastCleanup = _store.GetMeta("last_cleanup_at");
                    var due = string.IsNullOrWhiteSpace(lastCleanup)
                        || !DateTimeOffset.TryParse(lastCleanup, out var parsed)
                        || parsed < DateTimeOffset.UtcNow.AddHours(-24);
                    if (due) await CleanupAsync(settings, token);
                }
            }
            catch (OperationCanceledException)
            {
                return;
            }
            catch (Exception)
            {
                // Retry cleanup on the next pass, independently of mail sync.
            }

            try
            {
                if (await _authService.HasSignedInAccountAsync(settings))
                {
                    await SyncNowAsync(token);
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

            // Wait until the next interval elapses, or wake early if SetSyncInterval changes it.
            while (!token.IsCancellationRequested)
            {
                TimeSpan delay;
                lock (_stateSync)
                {
                    var target = _nextSyncAt ?? DateTimeOffset.UtcNow.AddMinutes(settings.SyncIntervalMinutes);
                    delay = target - DateTimeOffset.UtcNow;
                }
                if (delay <= TimeSpan.Zero) break;
                try
                {
                    var woke = await _scheduleWake.WaitAsync(delay, token);
                    if (!woke) break;
                }
                catch (OperationCanceledException)
                {
                    return;
                }
            }
        }
    }

    private async Task<JsonNode> SyncNowCoreAsync(CancellationToken cancellationToken)
    {
        var settings = _settingsStore.Load();
        var (account, token) = await _authService.AcquireMailTokenSilentAsync(settings, cancellationToken);
        var accountId = account.HomeAccountId.Identifier.ToLowerInvariant();

        using var client = new ImapClient { Timeout = ImapTimeoutMs };
        await client.ConnectAsync("outlook.office365.com", 993, SecureSocketOptions.SslOnConnect, cancellationToken);
        await client.AuthenticateAsync(new SaslMechanismOAuth2(token.Account.Username, token.AccessToken), cancellationToken);
        var inbox = client.Inbox;
        await inbox.OpenAsync(FolderAccess.ReadOnly, cancellationToken);
        var total = inbox.Count;
        var messages = new JsonArray();
        var batch = new List<CachedEmail>(PersistBatchSize);
        var cachedTotal = _store.Count();

        if (total > 0)
        {
            // Remove rows from an older UIDVALIDITY epoch so a mailbox reset cannot leave duplicates.
            _store.PruneStaleUidValidity(accountId, "Inbox", inbox.UidValidity);

            var query = settings.AutomaticCleanup
                ? SearchQuery.DeliveredAfter(DateTime.UtcNow.AddDays(-settings.EmailRetentionDays - 1))
                : SearchQuery.All;
            var uids = await inbox.SearchAsync(query, cancellationToken);
            var states = _store.CacheStates(accountId, "Inbox", inbox.UidValidity);
            var candidates = uids.Select(id =>
            {
                var cacheId = CachedEmail.ComputeCacheId(accountId, "Inbox", inbox.UidValidity, id.ToString());
                var exists = states.TryGetValue(cacheId, out var complete);
                return (id, exists, complete);
            }).Where(entry => !entry.complete).ToList();

            // New messages cannot be starved by repeated failures on older bodies.
            var pending = MailBatch.Select(candidates.Select(entry => (entry.id.Id, entry.exists, entry.complete)), 100)
                .Select(id => new UniqueId(id)).ToList();
            var summaries = pending.Count == 0
                ? Array.Empty<IMessageSummary>()
                : await inbox.FetchAsync(
                    pending,
                    MessageSummaryItems.Envelope | MessageSummaryItems.UniqueId | MessageSummaryItems.InternalDate | MessageSummaryItems.Size,
                    cancellationToken);

            var readBuffer = new byte[81920];
            var retentionCutoff = DateTimeOffset.UtcNow.AddDays(-settings.EmailRetentionDays);
            foreach (var summary in summaries)
            {
                if (!client.IsConnected) break;

                var uid = summary.UniqueId.ToString();
                var subject = DecodeHeaderText(summary.Envelope?.Subject);
                var sender = DecodeHeaderText(summary.Envelope?.From?.ToString());
                var received = summary.InternalDate ?? summary.Envelope?.Date;
                // Do not download expired messages again after cleanup. An unknown date
                // cannot be safely retained under an automatic retention policy.
                if (settings.AutomaticCleanup && (received is null || received < retentionCutoff))
                    continue;

                var date = received?.ToUniversalTime().ToString("o");
                string? body = null;
                string? bodyHtml = null;
                IReadOnlyList<CachedAttachment>? attachments = null;
                var fetchStatus = "pending";
                try
                {
                    if (summary.Size > AttachmentExtractor.MaxMessageBytes)
                    {
                        fetchStatus = "message_size_limit";
                        throw new MailServiceException("Message exceeds local download limit");
                    }
                    // Partial fetch imposes a server-side byte bound even if the size
                    // advertised in the summary is missing or wrong. Fall back to a full
                    // bounded fetch only if the server rejects ranged FETCH.
                    Stream part;
                    try
                    {
                        part = await inbox.GetStreamAsync(summary.UniqueId, 0, AttachmentExtractor.MaxMessageBytes + 1L, cancellationToken);
                    }
                    catch (ImapCommandException)
                    {
                        part = await inbox.GetStreamAsync(summary.UniqueId, cancellationToken);
                    }
                    catch (NotSupportedException)
                    {
                        part = await inbox.GetStreamAsync(summary.UniqueId, cancellationToken);
                    }

                    using var limited = new MemoryStream();
                    using (part)
                    {
                        int read;
                        while ((read = await part.ReadAsync(readBuffer, cancellationToken)) != 0)
                        {
                            if (limited.Length + read > AttachmentExtractor.MaxMessageBytes)
                            {
                                fetchStatus = "message_size_limit";
                                throw new MailServiceException("Message exceeds local download limit");
                            }
                            limited.Write(readBuffer, 0, read);
                        }
                    }
                    limited.Position = 0;
                    var message = await MimeMessage.LoadAsync(limited, cancellationToken);
                    var extracted = AttachmentExtractor.Extract(message);
                    if (!string.IsNullOrWhiteSpace(message.Subject)) subject = message.Subject;
                    if (message.From.Count > 0) sender = message.From.ToString();
                    var text = ExtractBodyText(message);
                    body = text.Length > 100_000 ? text[..100_000] : text;
                    var htmlText = message.HtmlBody;
                    bodyHtml = string.IsNullOrWhiteSpace(htmlText)
                        ? ""
                        : htmlText.Length > 200_000 ? htmlText[..200_000] : htmlText;
                    attachments = extracted;
                    fetchStatus = string.IsNullOrWhiteSpace(body) && string.IsNullOrWhiteSpace(bodyHtml)
                        ? "empty_body"
                        : "downloaded";
                }
                catch (OperationCanceledException) { throw; }
                catch (Exception)
                {
                    // Keep the envelope. A pending/body_error row is retried on the
                    // next synchronization rather than being silently completed.
                    if (fetchStatus == "pending") fetchStatus = "body_error";
                }

                var item = new CachedEmail(
                    uid, "Inbox", subject, sender, date, body, accountId,
                    inbox.UidValidity, attachments, fetchStatus, bodyHtml);
                messages.Add(new JsonObject
                {
                    ["uid"] = item.CacheId,
                    ["subject"] = subject,
                    ["from"] = sender,
                    ["date"] = date,
                });
                batch.Add(item);
                if (batch.Count >= PersistBatchSize)
                {
                    cachedTotal = _store.Upsert(batch);
                    batch.Clear();
                }
            }
        }

        if (batch.Count > 0)
        {
            cachedTotal = _store.Upsert(batch);
            batch.Clear();
        }

        try
        {
            if (client.IsConnected)
            {
                await client.DisconnectAsync(true, cancellationToken);
            }
        }
        catch
        {
            // Messages are already durably committed; ignore disconnect transport errors.
        }

        var syncedAt = DateTimeOffset.UtcNow.ToString("o");
        _store.SetMeta("last_sync_at", syncedAt);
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
}
