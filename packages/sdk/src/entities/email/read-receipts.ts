import type { ReadReceiptEvent } from '../../../generated/email/types.gen';
import type { MacroClient } from '../../utils/client';
import type { Link } from './link';
import { EmailMessage } from './message';
import type { EmailThread } from './thread';

/** One recorded open; automatic image loads do not prove a person read the mail. */
export interface EmailReadReceiptEvent {
  /** The tracked sent message. */
  message: EmailMessage;
  /** When the open request reached the service. */
  openedAt: string;
  /** Coarse device hint; image proxies and unrecognized clients stay unknown. */
  device: ReadReceiptEvent['device'];
  /** An external image, recognized proxy, or authenticated app open. */
  source: ReadReceiptEvent['source'];
  /** Current reader name for an authenticated app open; absent for external loads. */
  readerName?: string;
}

/** The newest recorded open for a thread in an owned or delegated sending inbox. */
export interface RecentEmailReadReceipt extends EmailReadReceiptEvent {
  /** The thread to open. */
  thread: EmailThread;
  /** The inbox holding the tracked sent message. */
  inbox: Link;
}

/** @internal Map history metadata without exposing storage identities. */
export function emailReadReceiptEvent(
  client: MacroClient,
  event: ReadReceiptEvent,
): EmailReadReceiptEvent {
  return {
    message: EmailMessage.byId(client, event.message_id),
    openedAt: event.observed_at,
    device: event.device,
    source: event.source,
    readerName: event.reader_name ?? undefined,
  };
}
