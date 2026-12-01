namespace CoursePlanner.MailService;

internal static class MailBatch
{
    // Newer UIDs first so messages beyond a coarse IMAP date filter are not
    // starved by older messages that fail the exact retention check.
    public static List<uint> Select(IEnumerable<(uint Id, bool Exists, bool Complete)> candidates, int limit) =>
        candidates.Where(item => !item.Complete)
            .OrderBy(item => item.Exists)
            .ThenByDescending(item => item.Id)
            .Take(limit)
            .Select(item => item.Id)
            .ToList();
}
