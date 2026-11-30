using MimeKit;

namespace CoursePlanner.MailService;

internal static class AttachmentExtractor
{
    public const int MaxMessageBytes = 10 * 1024 * 1024;
    public const int MaxAttachmentBytes = 2 * 1024 * 1024;
    private const int MaxAttachments = 10;

    // Never use MIME-provided names as filesystem paths. They are display labels only.
    private static string SafeName(string? name)
    {
        var input = string.IsNullOrWhiteSpace(name) ? "attachment" : name;
        var chars = input.Take(150).Select(c => char.IsControl(c) || c is '/' or '\\' ? '_' : c).ToArray();
        return new string(chars);
    }

    public static IReadOnlyList<CachedAttachment> Extract(MimeMessage message)
    {
        var attachments = new List<CachedAttachment>();
        foreach (var entity in message.Attachments)
        {
            if (attachments.Count == MaxAttachments)
            {
                attachments.Add(new CachedAttachment("Additional attachments omitted", "application/octet-stream", null, "count_limit"));
                break;
            }
            var name = SafeName(entity.ContentDisposition?.FileName ?? entity.ContentType.Name);
            var contentType = entity.ContentType.MimeType;
            if (entity is not MimePart part || part.Content is null)
            {
                attachments.Add(new CachedAttachment(name, contentType, null, "unsupported"));
                continue;
            }
            try
            {
                using var buffer = new BoundedBuffer(MaxAttachmentBytes);
                part.Content.DecodeTo(buffer);
                attachments.Add(new CachedAttachment(name, contentType, buffer.ToArray(), "cached"));
            }
            catch (AttachmentTooLargeException)
            {
                attachments.Add(new CachedAttachment(name, contentType, null, "size_limit"));
            }
        }
        return attachments;
    }

    private sealed class AttachmentTooLargeException : IOException;

    private sealed class BoundedBuffer(int limit) : MemoryStream
    {
        public override void Write(byte[] buffer, int offset, int count)
        {
            if (count > limit - Length) throw new AttachmentTooLargeException();
            base.Write(buffer, offset, count);
        }
        public override void Write(ReadOnlySpan<byte> buffer)
        {
            if (buffer.Length > limit - Length) throw new AttachmentTooLargeException();
            base.Write(buffer);
        }
        public override void WriteByte(byte value)
        {
            if (Length >= limit) throw new AttachmentTooLargeException();
            base.WriteByte(value);
        }
    }
}
