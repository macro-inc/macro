import { createSignal } from 'solid-js';
import {
  latestServerEmailSendRead,
  serverEmailSendsRead,
} from './server-sends';

/**
 * A send that left this document's queue, sent or cancelled. A server list read
 * before it left can still show it waiting (an immediate send is accepted with
 * its undo deadline as its send time), so its row is held back until a list
 * from a read numbered above `lastReadBefore` replaces that list.
 */
type DepartedSend = {
  attemptId: string;
  lastReadBefore: number;
};

// One record per document, so a status panel that mounts after a send left
// holds it back too.
const [held, setHeld] = createSignal<DepartedSend[]>([]);
let queued: readonly string[] = [];

const stillHeld = (send: DepartedSend) =>
  serverEmailSendsRead() <= send.lastReadBefore;

/** Records the queue's latest snapshot; sends missing from it have left. */
export function noteQueuedSends(attemptIds: readonly string[]) {
  const left = queued.filter((id) => !attemptIds.includes(id));
  queued = attemptIds;
  const kept = held().filter(stillHeld);
  if (left.length === 0 && kept.length === held().length) return;
  const lastReadBefore = latestServerEmailSendRead();
  setHeld([
    ...kept,
    ...left.map((attemptId) => ({ attemptId, lastReadBefore })),
  ]);
}

/** Whether the listed server sends may predate this send leaving the queue. */
export const departedSendHeld = (attemptId: string) =>
  held().some((send) => send.attemptId === attemptId && stillHeld(send));

/** Another account's sends never carry over. */
export function resetDepartedSends() {
  queued = [];
  setHeld([]);
}
