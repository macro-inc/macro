import {
  type ImagePolicy,
  type PreparedEmailBody,
  prepareEmailBody,
} from '@macro-inc/email-renderer';

/**
 * A message body as the Mail pane shows it, whatever read it came from. Both
 * HTML fields are untrusted mail.
 */
export interface MailBodyContent {
  html?: string | null;
  /** `html` with the quoted thread cut off, so the quote folds. */
  replylessHtml?: string | null;
  text?: string | null;
}

/**
 * An agent's mail is untrusted, and loading a remote image tells its sender
 * the mail was read, so remote images never load. Inline (`cid:`) images
 * have no authenticated path here and stay blocked too (`removeInlineImages`).
 */
const AGENT_MAIL_IMAGES: ImagePolicy = { remote: 'block' };

/**
 * The HTML to mount, or undefined when the message has no HTML and shows its
 * plain text instead.
 */
export function prepareMailBody(
  body: MailBodyContent,
  showQuotedContent: boolean
): PreparedEmailBody | undefined {
  if (!body.html?.trim()) return;
  return prepareEmailBody(
    {
      html: body.html,
      replylessHtml: body.replylessHtml,
    },
    { showQuotedContent, images: AGENT_MAIL_IMAGES }
  );
}

/** Drops inline images, which would otherwise show as broken. */
export function removeInlineImages(root: ParentNode) {
  for (const image of root.querySelectorAll('img[src^="cid:" i]'))
    image.remove();
}
