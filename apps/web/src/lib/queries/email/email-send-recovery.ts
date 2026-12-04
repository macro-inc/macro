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

/** Run `work` unless another tab is already running it under `name`. */
async function inOneTab(name: string, work: () => Promise<void>) {
  if (!navigator.locks) return await work();
  await navigator.locks.request(name, { ifAvailable: true }, async (lock) => {
    if (lock) await work();
  });
}

/** Finish durable Undo decisions even after the toast or composer has unmounted. */
export function createEmailSendRecovery(accountId: string) {
  let disposed = false;
  let running: Promise<void> | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const lifetime = new AbortController();
  const failures = new Set<string>();
  const retiring = new Set<string>();
  const cached = new Set<string>();
  function reportFailure(row: EmailSendIntent, error: unknown) {
    if (failures.has(row.uuid)) return;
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
  async function recover() {
    try {
      const rows = await readEmailSendIntents();
      for (const row of rows) {
        if (disposed) return;
        if (row.dispatchVersion !== 2 || row.accountId !== accountId) continue;
        const status = settledSendAttempt(row)?.status;
        if (status === 'SENT') {
          if (!retiring.has(row.uuid)) {
            retiring.add(row.uuid);
            fireAndForget(retireDelivered(row), 'email-send-recovery');
          }
          continue;
        }
        try {
          if (
            row.cancellationRequested &&
            (status === 'CANCELLED' ||
              (row.locallyCancelled &&
                !row.metadata.requiresServerConfirmation))
          )
            await restoreCancelledEmailSend(row);
          failures.delete(row.uuid);
        } catch (error) {
          reportFailure(row, error);
        }
      }
    } finally {
      running = undefined;
      if (!disposed) timer = setTimeout(wake, 5_000);
    }
  }
  /**
   * Cached thread pages still list a delivered message as a draft, or not at
   * all when it had no server draft before Send. Until its delivered copy and
   * its thread's first page are in the cache, the journal row is what shows a
   * newly opened page the message as sent, so the row goes only after those
   * cache writes, by one tab at a time.
   */
  async function retireDelivered(row: EmailSendIntent) {
    try {
      await inOneTab(`email-send-delivered:${row.uuid}`, async () => {
        if (!cached.has(row.uuid)) {
          cached.add(row.uuid);
          // Its outcome is on its span; the thread's own read brings the
          // message if this one could not.
          const attempt = settledSendAttempt(row);
          await cacheDeliveredEmailSend(
            row.metadata.payload.input.attempt,
            attempt?.threadId ?? attempt?.message?.threadId,
            lifetime.signal
          );
        }
        if (disposed) return;
        await retireEmailSendIntent(row);
      });
      failures.delete(row.uuid);
    } catch (error) {
      reportFailure(row, error);
    } finally {
      retiring.delete(row.uuid);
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
      lifetime.abort();
      unsubscribe();
      if (timer !== undefined) clearTimeout(timer);
    },
  };
}
