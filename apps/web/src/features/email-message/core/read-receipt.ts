import { t } from '@app/lib/i18n';
import type { EmailMessage } from './email-message';
import { formatShortDateTime } from './format-email-date';

/** Open tracking for one of the viewer's sent messages. */
export interface ReadReceipt {
  openCount: number;
  firstOpenedAt?: string;
  lastOpenedAt?: string;
  historicalOpenCount?: number;
}

/** Displayable activity with no inferred reader identity. */
export interface ReadReceiptActivity {
  id: string;
  threadId: string;
  messageId: string;
  observedAt: string;
  device: 'computer' | 'phone' | 'unknown';
  source: 'image' | 'proxy' | 'macro';
}

/** Keep the latest activity for each thread even when pages overlap on refresh. */
export function latestReceiptPerThread<
  T extends { id: string; threadId: string; observedAt: string },
>(events: readonly T[]): T[] {
  const newest = new Map<string, T>();
  const compare = (left: T, right: T) =>
    new Date(right.observedAt).getTime() -
      new Date(left.observedAt).getTime() || right.id.localeCompare(left.id);
  for (const event of events) {
    const previous = newest.get(event.threadId);
    if (!previous || compare(event, previous) < 0)
      newest.set(event.threadId, event);
  }
  return [...newest.values()].sort(compare);
}

/** An inbox the viewer owns or is a delegate of, with its send-as aliases. */
export interface ViewerInbox {
  id: string;
  email_address: string;
  sendAs?: readonly { email_address: string }[] | null;
}

const PIXEL_PATH = '/opens/';

/** A cheap admission check; the service verifies the stored image and message identity. */
export function carriesReadReceiptPixel(
  message: Pick<EmailMessage, 'body_html_sanitized' | 'body_replyless'>,
  prefixes: readonly string[]
): boolean {
  return prefixes.some(
    (prefix) =>
      message.body_html_sanitized?.includes(prefix) ||
      message.body_replyless?.includes(prefix)
  );
}

/** URL prefixes of read-receipt pixels served by these email-service hosts. */
export function readReceiptPixelPrefixes(hosts: readonly string[]): string[] {
  return hosts.map((host) => `${host.replace(/\/+$/, '')}${PIXEL_PATH}`);
}

/** Only a recipient reading their own copy counts as an open. The sender's
 * copies stay hidden, including one they received by CC'ing themselves, as do
 * copies seen only through sharing and every copy while inboxes load. */
export function showsReadReceiptPixel(
  message: Pick<EmailMessage, 'link_id' | 'from' | 'labels'>,
  inboxes: readonly ViewerInbox[]
): boolean {
  if (!inboxes.some((inbox) => inbox.id === message.link_id)) return false;
  // Gmail labels the sender's copy even when its alias lookup failed.
  if (message.labels.some((label) => label.provider_label_id === 'SENT'))
    return false;
  const from = message.from?.email.toLowerCase();
  if (!from) return true;
  return !inboxes.some(
    (inbox) =>
      inbox.email_address.toLowerCase() === from ||
      inbox.sendAs?.some((alias) => alias.email_address.toLowerCase() === from)
  );
}

export function readReceiptLabel(receipt: ReadReceipt): string {
  return receipt.openCount > 0
    ? t('emailThread.receiptsImageLoads', { count: receipt.openCount })
    : t('emailThread.receiptsNoActivity');
}

export function readReceiptDetail(receipt: ReadReceipt): string {
  const { openCount, firstOpenedAt, lastOpenedAt } = receipt;
  if (openCount === 0 || !lastOpenedAt)
    return t('emailThread.receiptsNoOpensYet');
  const last = formatShortDateTime(lastOpenedAt);
  if (openCount === 1 || !firstOpenedAt)
    return t('emailThread.receiptsOpenedAt', { time: last });
  return t('emailThread.receiptsOpenRange', {
    count: openCount,
    first: formatShortDateTime(firstOpenedAt),
    last,
  });
}

/** One visible open per expansion; mounting an offscreen/background message is not an open. */
export function createReadReceiptOpenRecorder(
  record: (messageId: string) => void
) {
  let recordedMessage: string | undefined;
  return (input: {
    messageId: string;
    expanded: boolean;
    visible: boolean;
    present: boolean;
    eligible: boolean;
  }) => {
    if (!input.expanded) {
      recordedMessage = undefined;
      return;
    }
    if (
      !input.messageId ||
      recordedMessage === input.messageId ||
      !input.visible ||
      !input.present ||
      !input.eligible
    )
      return;
    recordedMessage = input.messageId;
    record(input.messageId);
  };
}
