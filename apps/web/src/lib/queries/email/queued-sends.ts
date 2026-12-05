import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { ResultAsync } from 'neverthrow';
import { batch, createSignal, onCleanup, onMount } from 'solid-js';
import { noteQueuedSends, resetDepartedSends } from './departed-sends';
import {
  type EmailSendIntent,
  emailSendListed,
  fetchEmailSendStatus,
  readEmailSendIntents,
  settledSendAttempt,
  watchEmailSends,
} from './send-queue';
import { emailSendFailureKind, recordEmailSend } from './send-telemetry';

// One snapshot per document, so a surface that mounts after Send, such as the
// thread it opens, starts from what earlier surfaces already read.
const [intents, setIntents] = createSignal<EmailSendIntent[]>([]);
const [ready, setReady] = createSignal(false);
// The queue drops a send once it is delivered, and the app can deliver and drop
// it between two reads here. A listed send that left while on its way stays
// listed until one status check answers; a delivered one, once more, as
// delivered. A check that fails drops it, as if it had been undone.
const [departing, setDeparting] = createSignal<EmailSendIntent[]>([]);
let generation = 0;
let storageFailureReported = false;
let observers = 0;
let stopObserving: (() => void) | undefined;

async function settleDeparture(intent: EmailSendIntent) {
  const { attempt } = intent.metadata.payload.input;
  const status = await Telemetry.span('email.send.departure', async (span) => {
    span.setAttr('email_send.attempt_id', attempt.attemptId);
    span.setAttr('email_send.link_id', attempt.linkId);
    const answer = await ResultAsync.fromPromise(
      fetchEmailSendStatus(attempt),
      (error) => error
    );
    if (answer.isErr())
      span.error(
        `Email departure check failed: ${emailSendFailureKind(answer.error)}`
      );
    else span.setAttr('email_send.status', answer.value?.status ?? 'NONE');
    return answer;
  });
  const sent =
    status.isOk() && status.value?.status === 'SENT' ? status.value : null;
  setDeparting((list) =>
    sent
      ? list.map((row) =>
          row.uuid === intent.uuid
            ? {
                ...row,
                response: {
                  ...row.response,
                  cancelEmailSend: undefined,
                  sendEmailMessage: { attempt: sent },
                },
              }
            : row
        )
      : list.filter((row) => row.uuid !== intent.uuid)
  );
}

function noteDepartures(rows: EmailSendIntent[]) {
  const queued = (intent: EmailSendIntent) =>
    rows.some((row) => row.uuid === intent.uuid);
  const held = departing().filter(
    (intent) => !queued(intent) && settledSendAttempt(intent)?.status !== 'SENT'
  );
  const left = intents().filter(
    (intent) =>
      emailSendListed(intent) &&
      settledSendAttempt(intent)?.status !== 'SENT' &&
      !queued(intent)
  );
  if (!left.length && held.length === departing().length) return;
  setDeparting([...held, ...left]);
  for (const intent of left)
    fireAndForget(settleDeparture(intent), 'email-queued-sends');
}

async function refresh() {
  const current = ++generation;
  try {
    const rows = await readEmailSendIntents();
    if (current !== generation) return;
    storageFailureReported = false;
    batch(() => {
      noteDepartures(rows);
      setIntents(rows);
      noteQueuedSends(rows.map((row) => row.uuid));
      setReady(true);
    });
  } catch (error) {
    if (current !== generation) return;
    if (!storageFailureReported) {
      storageFailureReported = true;
      recordEmailSend({
        operation: 'refresh',
        outcome: 'error',
        failureKind: emailSendFailureKind(error),
      });
    }
    setReady(false); /* Missing storage is uncertainty, not an empty queue. */
  }
}

const wake = () => fireAndForget(refresh(), 'email-queued-sends');

function observe() {
  const unsubscribe = watchEmailSends(wake);
  window.addEventListener('online', wake);
  const interval = setInterval(wake, 5_000);
  return () => {
    unsubscribe();
    clearInterval(interval);
    window.removeEventListener('online', wake);
  };
}

/** Read at sign-in so the first compose starts unlocked; another account's
 * sends never carry over. */
export function setQueuedSendSession(accountId: string | undefined) {
  generation++;
  storageFailureReported = false;
  batch(() => {
    setIntents([]);
    setDeparting([]);
    resetDepartedSends();
    setReady(false);
  });
  if (accountId) wake();
}

/** Shared outbox observer; missed events are recovered by reading durable state. */
export function useQueuedEmailSends() {
  onMount(() => {
    wake();
    if (observers++ === 0) stopObserving = observe();
    onCleanup(() => {
      if (--observers > 0) return;
      stopObserving?.();
      stopObserving = undefined;
    });
  });
  return { intents, departing, ready, refresh };
}
