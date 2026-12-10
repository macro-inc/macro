import type { EmailMessage } from '../../email-message/core/email-message';
import { decodeBase64Utf8 } from './decode-base64';

/**
 * Quoted-thread markup other mail clients write. The composer's own quotes
 * are a `.macro_quote` block or the editor's `md-quote` blockquotes.
 */
const PROVIDER_QUOTE_SELECTOR = [
  '.gmail_quote',
  '#divRplyFwdMsg',
  '#appendonsend',
  '#stop_reply_editing',
  '#mail-editor-reference-message-container',
  '[data-test-id="message-viewer-reply-separator"]',
].join(', ');

/**
 * "On <date> <sender> wrote:", as Gmail, Superhuman and Apple Mail write it.
 * No word boundary before "On": a `<br>` adds no text, so the attribution
 * runs straight on from the reply ("do itOn Mon, ...").
 */
const ATTRIBUTION = /On\s[\s\S]{0,400}?\bwrote:/;

/** What the editor imports as the line; a quoted copy of it lost the attribute. */
const WATERMARK_ATTRIBUTE = 'data-watermark';

/**
 * The HTML a saved draft seeds the composer with, or `undefined` when it has
 * no HTML body.
 *
 * A reply started in another client (Superhuman, Gmail, Outlook) and synced
 * here carries that client's copy of the quoted thread as ordinary markup.
 * The composer appends its own quote when it sends, so seeding the editor
 * with the whole body sends the thread twice and shows it inline in the sent
 * message. Seed such a draft with the server's replyless body instead.
 */
export function draftEditorHtml(
  draft: Pick<
    EmailMessage,
    'body_html_sanitized' | 'body_replyless' | 'replying_to_id'
  >
): string | undefined {
  const encoded = draft.body_html_sanitized;
  if (!encoded) return undefined;
  const html = withMarkedSentQuote(withoutWatermark(decodeBase64Utf8(encoded)));
  const replyless = draft.body_replyless?.trim();
  if (!draft.replying_to_id || !replyless) return html;
  return carriesProviderQuote(html)
    ? trimTrailingBreaks(withoutWatermark(replyless))
    : html;
}

/**
 * The composer's quote in a body built to send, without the reopen mark. Not
 * one inside a quote: a message sent from Macro carries its own, unmarked
 * once its provider's copy drops the composer's attributes.
 */
function sentQuotes(body: HTMLElement): Element[] {
  return Array.from(
    body.querySelectorAll('div.macro_quote:not([data-classed-block])')
  ).filter(
    (quote) =>
      !quote.parentElement?.closest(
        '.macro_quote, .gmail_quote, blockquote, [data-html-render]'
      )
  );
}

/**
 * Whether a saved body was built to send (a scheduled reply, or one whose
 * send was undone): the composer appended its quote without the mark that
 * reopens it as the appended thread.
 */
export function carriesSentQuote(html: string): boolean {
  if (!html.includes('macro_quote')) return false;
  const { body } = new DOMParser().parseFromString(html, 'text/html');
  return sentQuotes(body).length > 0;
}

/**
 * Marks the quote of a body built to send so the editor reopens it as the
 * thread it appends. Read as the note's own text, it would be saved without
 * the mark, and the next send would append the thread again.
 */
function withMarkedSentQuote(html: string): string {
  if (!html.includes('macro_quote')) return html;
  const { body } = new DOMParser().parseFromString(html, 'text/html');
  const quotes = sentQuotes(body);
  if (quotes.length === 0) return html;
  for (const quote of quotes) quote.setAttribute('data-classed-block', 'true');
  return body.innerHTML;
}

/**
 * Send Later used to save the free plan's "Sent with Macro" line into the
 * draft, and a reopened draft wraps it in a block of its own. No plan adds
 * the line any more: drop it and its emptied block so the composer neither
 * shows nor sends it.
 */
function withoutWatermark(html: string): string {
  if (!html.includes(WATERMARK_ATTRIBUTE)) return html;
  const { body } = new DOMParser().parseFromString(html, 'text/html');
  for (const watermark of body.querySelectorAll(`[${WATERMARK_ATTRIBUTE}]`)) {
    const block = watermark.parentElement;
    watermark.remove();
    if (block && block !== body && isEmptyBlock(block)) block.remove();
  }
  return body.innerHTML;
}

function isEmptyBlock(block: Element): boolean {
  return (
    (block.textContent ?? '').trim() === '' && !block.querySelector(':not(br)')
  );
}

function carriesProviderQuote(html: string): boolean {
  const { body } = new DOMParser().parseFromString(html, 'text/html');
  // The composer's own quoted thread: it is imported and re-sent as is.
  if (body.querySelector('.macro_quote')) return false;
  if (body.querySelector(PROVIDER_QUOTE_SELECTOR)) return true;
  // A plain blockquote under an attribution line. Blockquotes the editor
  // wrote carry `md-quote` and are the user's own content.
  return (
    !!body.querySelector('blockquote:not(.md-quote)') &&
    ATTRIBUTION.test(body.textContent ?? '')
  );
}

/** The cut leaves the blank lines that separated the reply from the thread. */
function trimTrailingBreaks(html: string): string {
  return html.replace(/(?:\s|<br\s*\/?>)+$/i, '');
}
