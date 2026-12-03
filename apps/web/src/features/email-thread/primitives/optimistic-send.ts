import { deepEqual } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, createMemo, on } from 'solid-js';
import type {
  EmailComposeContext,
  OutgoingEmail,
} from '../../email-compose/context/compose-capabilities';
import type { EmailMessage } from '../../email-message/core/email-message';
import { operationDescription } from '../../email-message/core/message-operation';
import type { EmailThreadSource } from '../context/email-thread-context';
import type { EmailThread } from '../core/email-thread';
import { messageTime } from '../core/thread-messages';

type PendingSend = {
  send: OutgoingEmail;
  shownAt: string;
  /** The messages the thread read held when the send was first shown. */
  before: readonly string[];
};
type SentMessage = { sendAttemptId: string; messageIds: readonly string[] };

/**
 * The server accepted it and holds it until its undo window ends, with no
 * problem to report about the send.
 */
const heldForDelivery = (message: EmailMessage) =>
  !message.is_draft &&
  !message.internal_date_ts &&
  (message.scheduled_send_time != null ||
    message.scheduled_send_status != null) &&
  !(message.operation && operationDescription(message.operation));

/**
 * Gives each send one of its candidate copies and each copy to one send, so
 * that every send that can have a copy gets one: a send shown later can see
 * fewer copies than one shown before it.
 */
function claimCopies(candidates: ReadonlyMap<PendingSend, readonly string[]>) {
  const claimedBy = new Map<string, PendingSend>();
  const claim = (entry: PendingSend, tried: Set<string>): boolean => {
    for (const id of candidates.get(entry) ?? []) {
      if (tried.has(id)) continue;
      tried.add(id);
      const holder = claimedBy.get(id);
      if (holder && !claim(holder, tried)) continue;
      claimedBy.set(id, entry);
      return true;
    }
    return false;
  };
  for (const entry of candidates.keys()) claim(entry, new Set());
  return [...claimedBy.keys()];
}

const deliveredCopy = (message: EmailMessage) =>
  !message.is_draft && !heldForDelivery(message);

/**
 * The server's copy of a send the outbox has no answer for yet, which it
 * names only once that answer arrives: new since Send, held, from the
 * send's inbox and replying to the same message.
 */
const unansweredCopy = (entry: PendingSend, message: EmailMessage) =>
  entry.send.sendTime === undefined &&
  !entry.send.delivered &&
  heldForDelivery(message) &&
  !entry.before.includes(message.db_id) &&
  message.link_id === entry.send.inboxId &&
  (message.replying_to_id ?? null) ===
    (entry.send.message.replying_to_id ?? null);

/** Show approved sends as sent in this surface until the thread read catches up. */
export function createOptimisticThreadSend(
  source: EmailThreadSource,
  compose: Pick<EmailComposeContext, 'delivery' | 'accounts' | 'viewerEmail'>
): EmailThreadSource {
  // The outbox lists every send again each time it checks on one. A sent
  // reply's card must keep its message while nothing changed: its operation
  // notice remounts with it, and a remount restarts that notice's poll.
  const outgoing = createMemo(() => compose.delivery.outgoing?.() ?? [], [], {
    equals: deepEqual,
  });
  const tracked = createMemo(
    (previous: { pending: PendingSend[]; confirmed: Set<string> }) => {
      const messages = source.thread()?.messages ?? [];
      const live = outgoing();
      const confirmed = new Set(previous.confirmed);
      const pending: PendingSend[] = [];
      for (const send of [
        ...live,
        // A delivered send leaves the outbox before this read may show it.
        ...previous.pending
          .map((entry) => entry.send)
          .filter(
            (send) =>
              send.delivered &&
              !live.some((row) => row.sendAttemptId === send.sendAttemptId)
          ),
      ]) {
        if (confirmed.has(send.sendAttemptId)) continue;
        // Until delivery the server's copy has no date: this one stands in,
        // unless that copy reports a problem with the send.
        if (
          messages.some(
            (message) =>
              deliveredCopy(message) && send.messageIds.includes(message.db_id)
          )
        ) {
          // Once the read shows it, a later deletion must not resurrect it.
          confirmed.add(send.sendAttemptId);
          continue;
        }
        const shown = previous.pending.find(
          (entry) => entry.send.sendAttemptId === send.sendAttemptId
        );
        pending.push({
          send,
          shownAt: shown?.shownAt ?? new Date().toISOString(),
          before: shown?.before ?? messages.map((message) => message.db_id),
        });
      }
      return { pending, confirmed };
    },
    { pending: [], confirmed: new Set<string>() }
  );

  // The server's copy changes on delivery, and again when a cancelled or
  // failed send returns to a draft; read the thread at either moment.
  createEffect(
    on(outgoing, (current, previous: OutgoingEmail[] = []) => {
      const id = source.id();
      const find = (list: OutgoingEmail[], send: OutgoingEmail) =>
        list.find((row) => row.sendAttemptId === send.sendAttemptId);
      const delivered = current.some(
        (send) =>
          send.delivered &&
          send.threadIds.includes(id) &&
          !find(previous, send)?.delivered
      );
      const returned = previous.some(
        (send) =>
          !send.delivered && send.threadIds.includes(id) && !find(current, send)
      );
      if (delivered || returned)
        fireAndForget(source.refresh(), 'email-thread-send');
    })
  );

  function sentMessage(
    current: EmailThread,
    entry: PendingSend,
    goesOut: string
  ): EmailMessage {
    const { send, shownAt } = entry;
    const existing = current.messages.find((message) =>
      send.messageIds.includes(message.db_id)
    );
    const inbox = compose.accounts
      .inboxes()
      .find((inbox) => inbox.id === send.inboxId);
    return {
      ...existing,
      ...send.message,
      db_id: existing?.db_id ?? send.messageIds[0],
      thread_db_id: current.db_id,
      link_id: inbox?.id ?? current.link_id,
      from: inbox
        ? {
            email: inbox.email_address,
            name: inbox.displayName,
            photo_url: inbox.photo_url,
          }
        : (existing?.from ?? { email: compose.viewerEmail() ?? '' }),
      body_replyless: null,
      is_draft: false,
      is_read: existing?.is_read ?? true,
      scheduled_send_time: goesOut,
      scheduled_send_status: null,
      created_at: existing?.created_at ?? shownAt,
      updated_at: shownAt,
      internal_date_ts: shownAt,
      sent_at: shownAt,
      attachments: existing?.attachments ?? [],
      attachments_draft: existing?.attachments_draft ?? [],
      attachments_forwarded: existing?.attachments_forwarded ?? [],
      labels:
        existing?.labels.filter(
          (label) => label.provider_label_id !== 'DRAFT'
        ) ?? [],
    };
  }

  const thread = () => {
    const current = source.thread();
    if (!current) return;
    const sends = tracked().pending.filter(
      ({ send }) =>
        send.threadIds.includes(current.db_id) ||
        current.messages.some((message) =>
          send.messageIds.includes(message.db_id)
        )
    );
    if (!sends.length) return current;
    const ids = new Set(sends.flatMap(({ send }) => send.messageIds));
    const known = new Set(sent().flatMap((entry) => entry.messageIds));
    const candidates = new Map(
      sends
        .filter(
          (entry) =>
            !current.messages.some(
              (message) =>
                !message.is_draft &&
                entry.send.messageIds.includes(message.db_id)
            )
        )
        .map((entry) => [
          entry,
          current.messages
            .filter(
              (message) =>
                !ids.has(message.db_id) &&
                !known.has(message.db_id) &&
                unansweredCopy(entry, message)
            )
            .map((message) => message.db_id),
        ])
    );
    for (const id of claimCopies(candidates)) ids.add(id);
    const shown = current.messages.filter((message) => !ids.has(message.db_id));
    // A send sorts at the time it goes out. Until the server accepts it and
    // says when, it goes out after everything the thread shows and every
    // send accepted before it.
    let latest = Math.max(
      ...[
        ...shown
          .filter((message) => !message.is_draft)
          .map((message) => messageTime(message)),
        ...sends.map(({ send }) => Date.parse(send.sendTime ?? '')),
      ].filter((time) => Number.isFinite(time))
    );
    const projected = sends.map((entry) => {
      const goesOut =
        entry.send.sendTime ??
        new Date(Math.max(Date.parse(entry.shownAt), latest + 1)).toISOString();
      const at = Date.parse(goesOut);
      if (Number.isFinite(at)) latest = Math.max(latest, at);
      return sentMessage(current, entry, goesOut);
    });
    return { ...current, messages: [...shown, ...projected] };
  };

  // A delivered send leaves the outbox, but its message is still the reader's.
  // Its ids stay together: the server's copy can have an id of its own.
  const sent = createMemo<readonly SentMessage[]>((previous) => {
    const next = [...previous];
    let changed = false;
    for (const send of outgoing()) {
      const at = next.findIndex(
        (entry) => entry.sendAttemptId === send.sendAttemptId
      );
      const known = at < 0 ? [] : next[at].messageIds;
      const added = send.messageIds.filter((id) => !known.includes(id));
      if (!added.length) continue;
      changed = true;
      const entry = {
        sendAttemptId: send.sendAttemptId,
        messageIds: [...known, ...added],
      };
      if (at < 0) next.push(entry);
      else next[at] = entry;
    }
    return changed ? next : previous;
  }, []);
  const sends = createMemo(() => sent().map((entry) => entry.messageIds));

  return { ...source, thread, sends };
}
