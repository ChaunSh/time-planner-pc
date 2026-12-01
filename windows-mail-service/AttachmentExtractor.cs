using MimeKit;

namespace CoursePlanner.MailService;

internal static class AttachmentExtractor
{
    public const int MaxMessageBytes = 10 * 1024 * 1024;
    public const int MaxAttachmentBytes = 2 * 1024 * 1024;
    private const int MaxAttachments = 10;
    private const int MaxInlineImages = 20;
    public const int MaxTotalExtractedParts = MaxAttachments + 1 + MaxInlineImages;

    // Never use MIME-provided names as filesystem paths. They are display labels only.
    private static string SafeName(string? name)
    {
        var input = string.IsNullOrWhiteSpace(name) ? "attachment" : name;
        var chars = input.Take(150).Select(c => char.IsControl(c) || c is '/' or '\\' ? '_' : c).ToArray();
        return new string(chars);
    }

    public static IReadOnlyList<CachedAttachment> Extract(MimeMessage message)
    {
        var regular = new List<CachedAttachment>();
        var inlineImages = new List<CachedAttachment>();
        var regularOverflow = false;

        // Walk all MIME parts, not only Content-Disposition: attachment. Inline
        // images in multipart/related bodies carry a Content-ID and are needed
        // to preserve the message layout in the analysis PDF. Keep separate caps
        // so inline signature icons never starve real PDF attachments.
        foreach (var part in message.BodyParts.OfType<MimePart>())
        {
            if (part.Content is null) continue;
            var hasContentId = !string.IsNullOrWhiteSpace(part.ContentId);
            if (!part.IsAttachment && !hasContentId) continue;

            var isInlineOnly = !part.IsAttachment && hasContentId;
            if (isInlineOnly)
            {
                if (inlineImages.Count >= MaxInlineImages) continue;
            }
            else if (regular.Count >= MaxAttachments)
            {
                regularOverflow = true;
                continue;
            }

            var name = SafeName(part.ContentDisposition?.FileName ?? part.ContentType.Name ?? part.FileName);
            var contentType = part.ContentType.MimeType;
            CachedAttachment item;
            try
            {
                using var buffer = new BoundedBuffer(MaxAttachmentBytes);
                part.Content.DecodeTo(buffer);
                item = new CachedAttachment(name, contentType, buffer.ToArray(), "cached", part.ContentId);
            }
            catch (AttachmentTooLargeException)
            {
                item = new CachedAttachment(name, contentType, null, "size_limit", part.ContentId);
            }

            if (isInlineOnly) inlineImages.Add(item);
            else regular.Add(item);
        }

        if (regularOverflow)
        {
            regular.Add(new CachedAttachment("Additional attachments omitted", "application/octet-stream", null, "count_limit"));
        }
        regular.AddRange(inlineImages);
        return regular;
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
