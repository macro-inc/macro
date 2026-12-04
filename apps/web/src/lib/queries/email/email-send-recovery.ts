import { fireAndForget } from '@core/util/fireAndForget';
import { cacheDeliveredEmailSend } from './graphql/delivered-send';
import {
  type EmailSendIntent,
  readEmailSendIntents,
  restoreCancelledEmailSend,
  retireEmailSendIntent,
  settledSendAttempt,
  watchEmailSends,
} from './send-queue';
import { emailSendFailureKind, recordEmailSend } from './send-telemetry';

/** Finish durable Undo decisions even after the toast or composer has unmounted. */
export function createEmailSendRecovery(
  accountId: string,
  cacheDelivered: typeof cacheDeliveredEmailSend = cacheDeliveredEmailSend
) {
  let disposed = false;
  let running: Promise<void> | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const failures = new Set<string>();
  const cached = new Set<string>();
  async function recover() {
    try {
      const rows = await readEmailSendIntents();
      for (const row of rows) {
        if (disposed) return;
        if (row.dispatchVersion !== 2 || row.accountId !== accountId) continue;
        try {
          const status = settledSendAttempt(row)?.status;
          if (status === 'SENT') {
            // Cached thread pages still list the message as a draft. Until its
            // delivered copy is in the cache, the journal row is what shows a
            // newly opened page the message as sent.
            await cacheDeliveredQuietly(row);
            if (disposed) return;
            await retireEmailSendIntent(row);
          } else if (
            row.cancellationRequested &&
            (status === 'CANCELLED' ||
              (row.locallyCancelled &&
                !row.metadata.requiresServerConfirmation))
          )
            await restoreCancelledEmailSend(row);
          failures.delete(row.uuid);
        } catch (error) {
          if (!failures.has(row.uuid)) {
            failures.add(row.uuid);
            recordEmailSend(
              {
                operation: 'restore',
                outcome: 'error',
                failureKind: emailSendFailureKind(error),
              },
              row
            );
          }
        }
      }
    } finally {
      running = undefined;
      if (!disposed) timer = setTimeout(wake, 5_000);
    }
  }
  async function cacheDeliveredQuietly(row: EmailSendIntent) {
    if (cached.has(row.uuid)) return;
    cached.add(row.uuid);
    try {
      await cacheDelivered(row.metadata.payload.input.attempt);
    } catch {
      // Recorded on its span; the thread's own read brings the message later.
    }
  }
  function wake() {
    if (disposed || running) return;
    if (timer !== undefined) clearTimeout(timer);
    running = Promise.resolve().then(recover);
    fireAndForget(running, 'email-send-recovery');
  }
  const unsubscribe = watchEmailSends(wake);
  wake();
  return {
    dispose() {
      disposed = true;
      unsubscribe();
      if (timer !== undefined) clearTimeout(timer);
    },
  };
}
