import { fireAndForget } from '@core/util/fireAndForget';
import { ResultAsync } from 'neverthrow';
import { batch, createSignal, onCleanup, onMount } from 'solid-js';
import { noteQueuedSends, resetDepartedSends } from './departed-sends';
import { emailSendInProgress } from './send-intent';
import {
  type EmailSendIntent,
  fetchEmailSendStatus,
  readEmailSendIntents,
  settledSendAttempt,
  watchEmailSends,
} from './send-queue';
import {
  emailSendFailureKind,
  recordEmailSend,
  traceEmailSend,
} from './send-telemetry';

// One snapshot per document, so a surface that mounts after Send, such as the
// thread it opens, starts from what earlier surfaces already read.
const [intents, setIntents] = createSignal<EmailSendIntent[]>([]);
const [ready, setReady] = createSignal(false);
// The queue drops a send once it is delivered, and the app can deliver and drop
// it between two reads here. A send that left while on its way stays listed
// until the server says how it ended; a delivered one, once more, as delivered.
const [departing, setDeparting] = createSignal<EmailSendIntent[]>([]);
let generation = 0;
let session = 0;
let storageFailureReported = false;
let observers = 0;
let stopObserving: (() => void) | undefined;

async function settleDeparture(intent: EmailSendIntent) {
  const current = session;
  const started = performance.now();
  const { attempt } = intent.metadata.payload.input;
  const status = await ResultAsync.fromPromise(
    traceEmailSend('status', attempt, () => fetchEmailSendStatus(attempt)),
    (error) => error
  );
  recordEmailSend(
    status.isOk()
      ? {
          operation: 'status',
          outcome: 'observed',
          status: status.value?.status,
          durationMs: performance.now() - started,
        }
      : {
          operation: 'status',
          outcome: 'error',
          failureKind: emailSendFailureKind(status.error),
          durationMs: performance.now() - started,
        },
    intent
  );
  if (current !== session) return;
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
    (intent) => emailSendInProgress(intent) && !queued(intent)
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
  session++;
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
