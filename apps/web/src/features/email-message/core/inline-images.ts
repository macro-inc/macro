import type { EmailAttachment } from './email-message';

/** Content-IDs compare without the angle brackets their MIME headers carry. */
export function normalizeContentId(contentId: string): string {
  return contentId.replace(/[<>]/g, '').trim();
}

/** Content-IDs of the attachments an HTML body shows inline through `cid:`. */
export function inlineContentIds(html: string): Set<string> {
  const ids = new Set<string>();
  for (const match of html.matchAll(
    /<img\b[^>]*?\ssrc=["']cid:([^"']+)["']/gi
  )) {
    const id = normalizeContentId(match[1]);
    if (id) ids.add(id);
  }
  return ids;
}

/**
 * Whether a body showing `shownInline` shows the attachment with this
 * Content-ID inline, so the thread leaves it out of its attachment list. The
 * email service stores the same answer on each attachment
 * (`email_utils::inline_images`); `inline-images-cases.json` holds the cases
 * both must agree on.
 */
export function isShownInline(
  contentId: string | null | undefined,
  shownInline: ReadonlySet<string>
): boolean {
  if (!contentId) return false;
  return shownInline.has(normalizeContentId(contentId));
}

/** The attachment an image's `cid:` source shows, if the message has it. */
export function attachmentForCidSource<
  Attachment extends Pick<EmailAttachment, 'content_id'>,
>(
  src: string,
  attachments: readonly Attachment[] | null | undefined
): Attachment | undefined {
  if (!src.startsWith('cid:')) return;
  const contentId = normalizeContentId(src.slice(4));
  if (!contentId) return;
  return attachments?.find(
    (attachment) =>
      attachment.content_id &&
      normalizeContentId(attachment.content_id) === contentId
  );
}

/** Static-file ids of the attachments that have a copy there, by Content-ID. */
export function staticFileIdsByContentId(
  attachments: readonly EmailAttachment[] | null | undefined
): Map<string, string> {
  const fileIds = new Map<string, string>();
  for (const { content_id, sfs_id } of attachments ?? []) {
    if (content_id && sfs_id)
      fileIds.set(normalizeContentId(content_id), sfs_id);
  }
  return fileIds;
}
