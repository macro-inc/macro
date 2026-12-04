import { fireAndForget } from '@core/util/fireAndForget';
import {
  createMutationQueueOwner,
  type OwnerLocks,
  type OwnerNames,
  type PageLifecycle,
} from '@graphql-cache/exchange/mutation-queue-owner';
import type { EmailSendAttemptFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { CombinedError } from '@urql/core';
import type {
  createLocalDraftStore,
  DraftStorageSession,
} from './local-draft-store';
import {
  type EmailSendIntent,
  emailSendDelivering,
  emailSendInProgress,
  emailSendLeased,
  usableEmailSendIntents,
} from './send-intent';

type Journal = Pick<
  ReturnType<typeof createLocalDraftStore>,
  'sends' | 'claimSend' | 'settleSend' | 'subscribe'
>;

/**
 * Whether this attempt runs on a claim taken from a page that is gone, and
 * whether its own claim was made under a live owner, which another page can
 * take over as soon as this page goes.
 */
export type EmailSendDispatchContext = {
  leaseTakeover: boolean;
  liveOwner: boolean;
};

const OWNER_NAMES: OwnerNames = {
  live: 'email-send-live:',
  plain: 'email-send:',
  lock: 'email-send-owner:',
};
// The browser grants a page's owner lock asynchronously, and a claim made
// before the grant waits out its lease if the page goes. A new or restored page
// waits this long for the grant before it claims.
const OWNER_GRANT_WAIT_MS = 1_000;
const OWNER_GRANT_POLL_MS = 50;

function browserLocks(): OwnerLocks | undefined {
  try {
    const locks =
      typeof navigator === 'undefined' ? undefined : navigator.locks;
    return typeof locks?.request === 'function' ? locks : undefined;
  } catch {
    return undefined;
  }
}

/** One authenticated account owns this runner. Database leases coordinate tabs. */
export function createEmailSendDispatcher(options: {
  session: DraftStorageSession;
  journal: Journal;
  submit(
    intent: EmailSendIntent,
    signal: AbortSignal,
    context: EmailSendDispatchContext
  ): Promise<EmailSendAttemptFieldsFragment>;
  cancel(
    intent: EmailSendIntent,
    signal: AbortSignal,
    context: EmailSendDispatchContext
  ): Promise<EmailSendAttemptFieldsFragment>;
  status(
    intent: EmailSendIntent,
    signal: AbortSignal,
    context: EmailSendDispatchContext
  ): Promise<EmailSendAttemptFieldsFragment | null>;
  report(intent: EmailSendIntent, error?: unknown): void;
  /** The provider delivered the send; told once, by the tab holding its lease. */
  sent?(intent: EmailSendIntent, attempt: EmailSendAttemptFieldsFragment): void;
  /** The browser's Web Locks unless given; without them leases only expire. */
  locks?: OwnerLocks;
  /** Where `pagehide` and `pageshow` arrive; the window unless given. */
  page?: PageLifecycle;
}) {
  const worker = crypto.randomUUID();
  const controllers = new Set<AbortController>();
  const inFlight = new Map<string, Promise<void>>();
  let disposed = false;
  let running: Promise<void> | undefined;
  let rerun = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let awaitingGrant = false;
  let grantWaitFrom = Date.now();
  let pageHidden = false;
  const locks = options.locks ?? browserLocks();
  const page =
    options.page ??
    (typeof addEventListener === 'function' ? globalThis : undefined);
  // Claims carry this page's live owner while it holds that owner's Web Lock.
  // The browser releases the lock when the page goes (reload, close, quit) and
  // the owner lets it go on `pagehide`, so another page can retry the claims
  // at once instead of waiting out their leases. See mutation-queue-owner.ts.
  const owner = createMutationQueueOwner(worker, locks, page, OWNER_NAMES);
  // A hidden page let its owner go and is leaving or frozen, so it claims
  // nothing until it is shown again. A restored page asks for a new lock.
  const lifecycle = new AbortController();
  page?.addEventListener(
    'pagehide',
    () => {
      pageHidden = true;
    },
    { signal: lifecycle.signal }
  );
  page?.addEventListener(
    'pageshow',
    (event) => {
      pageHidden = false;
      if ('persisted' in event && event.persisted === true) {
        grantWaitFrom = Date.now();
        schedule();
      }
    },
    { signal: lifecycle.signal }
  );
  const live = (claimOwner: string) => claimOwner.startsWith(OWNER_NAMES.live);
  /** Owners whose pages have been hidden or gone; their claims are free. */
  const departed = new Set<string>();
  const watched = new Set<string>();
  async function watchOwner(holder: string) {
    if (watched.has(holder)) return;
    const departure = owner.departed(holder);
    if (!departure) return;
    watched.add(holder);
    try {
      await departure;
    } catch {
      // Whether that page is gone is unknown, so its lease stands; a later
      // run asks again.
      watched.delete(holder);
      return;
    }
    departed.add(holder);
    schedule();
  }
  // A reply to a message this device is still delivering waits for it; the
  // server would refuse the reply. A cancelled or failed target releases it.
  const awaitsReplyTarget = (
    row: EmailSendIntent,
    rows: readonly EmailSendIntent[]
  ) => {
    const target = row.metadata.payload.input.message.replyingToId;
    if (target == null || row.submissionStarted || row.cancellationRequested)
      return false;

    return emailSendDelivering(
      rows.filter((other) => other.uuid !== row.uuid),
      String(target)
    );
  };
  async function dispatch(row: EmailSendIntent) {
    const now = Date.now();
    const claimOwner = owner.claimOwner();
    const context = {
      leaseTakeover: emailSendLeased(row, now),
      liveOwner: live(claimOwner),
    };
    const claimed = await options.journal.claimSend(
      options.session,
      row.uuid,
      claimOwner,
      now,
      departed
    );
    if (!claimed?.dispatch || disposed) return;
    const controller = new AbortController();
    controllers.add(controller);
    const timeout = setTimeout(() => controller.abort(), 15_000);
    const leaseGeneration = claimed.dispatch.generation;
    // A page that was hidden let its owner go, and another page may have taken
    // this claim over since. Hand it back unsent; the next run claims it under
    // the page's new owner.
    const handBack = async () => {
      await options.journal.settleSend(
        options.session,
        row.uuid,
        claimOwner,
        leaseGeneration,
        { nextAttemptAt: Date.now() }
      );
    };
    try {
      let attempt: EmailSendAttemptFieldsFragment | null;
      if (!owner.holds(claimOwner)) {
        await handBack();
        return;
      }
      if (claimed.cancellationRequested) {
        attempt = await options.cancel(claimed, controller.signal, context);
      } else if (row.submissionStarted || row.phase === 'committed') {
        attempt = await options.status(claimed, controller.signal, context);
        if (!attempt && row.phase !== 'committed') {
          if (disposed) return;
          if (!owner.holds(claimOwner)) {
            await handBack();
            return;
          }
          attempt = await options.submit(claimed, controller.signal, context);
        }
        if (!attempt)
          throw new Error('Server acceptance could not be confirmed');
      } else {
        attempt = await options.submit(claimed, controller.signal, context);
      }
      if (disposed) return;
      const settled = await options.journal.settleSend(
        options.session,
        row.uuid,
        claimOwner,
        leaseGeneration,
        {
          attempt,
          nextAttemptAt: Date.now() + 5_000,
        }
      );
      // A tab that lost the lease leaves the delivery to the one holding it.
      if (settled && attempt?.status === 'SENT')
        options.sent?.(claimed, attempt);
      options.report(claimed);
    } catch (error) {
      if (disposed) return;
      const codes =
        error instanceof CombinedError
          ? error.graphQLErrors.map((entry) => entry.extensions.code)
          : [];
      const rejected = codes.some((code) =>
        [
          'INVALID',
          'INVALID_SENDER',
          'SEND_ATTEMPT_CONFLICT',
          'DRAFT_ALREADY_SENT',
          'DRAFT_VERSION_CONFLICT',
          'NOT_FOUND',
          'INBOX_NOT_FOUND',
          'FORBIDDEN',
        ].includes(String(code))
      );
      const needsAuthentication =
        codes.some((code) =>
          ['UNAUTHENTICATED', 'UNAUTHORIZED', 'NEEDS_REAUTH'].includes(
            String(code)
          )
        ) ||
        (error instanceof CombinedError && error.response?.status === 401);
      // No HTTP response and no timeout of ours: the request found no server.
      const unreachable =
        error instanceof CombinedError &&
        !!error.networkError &&
        !error.response &&
        error.networkError.name !== 'AbortError';
      const backoff = Math.min(
        30_000,
        1_000 * 2 ** Math.min(claimed.dispatch.failures, 5)
      );
      const retryAfter =
        error instanceof CombinedError
          ? Number(error.response?.headers.get('retry-after')) * 1_000
          : 0;
      await options.journal.settleSend(
        options.session,
        row.uuid,
        claimOwner,
        leaseGeneration,
        {
          failed: rejected && !claimed.cancellationRequested,
          // Only the first exclusive submission can prove that no earlier
          // request was accepted. A status rejection after a timeout cannot.
          rejectedBeforeAdmission:
            claimed.dispatchVersion === 2 &&
            leaseGeneration === 1 &&
            !row.submissionStarted &&
            row.phase !== 'committed' &&
            !claimed.cancellationRequested &&
            error instanceof CombinedError &&
            !error.networkError &&
            error.graphQLErrors.every(
              (entry) =>
                !entry.path ||
                (entry.path.length === 1 &&
                  entry.path[0] === 'sendEmailMessage')
            ) &&
            codes.length > 0 &&
            codes.every((code) =>
              ['INBOX_NOT_FOUND', 'FORBIDDEN'].includes(String(code))
            ),
          paused: needsAuthentication,
          error: needsAuthentication
            ? 'Reconnect your email account, then check status to resume.'
            : rejected
              ? 'Review this message before sending again.'
              : unreachable
                ? 'Waiting for a connection.'
                : 'Waiting to confirm server acceptance.',
          nextAttemptAt:
            Date.now() +
            Math.max(retryAfter || 0, backoff * (0.8 + Math.random() * 0.4)),
        }
      );
      options.report(claimed, error);
    } finally {
      clearTimeout(timeout);
      controllers.delete(controller);
    }
  }
  async function run() {
    try {
      const rows = usableEmailSendIntents(
        await options.journal.sends(options.session)
      ).filter(emailSendInProgress);
      if (disposed) return;
      const now = Date.now();
      for (const row of rows) {
        const holder = row.dispatch?.owner;
        if (holder !== undefined && emailSendLeased(row, now))
          fireAndForget(watchOwner(holder), 'email-outbox');
      }
      awaitingGrant =
        !!locks &&
        !live(owner.claimOwner()) &&
        now >= grantWaitFrom &&
        now - grantWaitFrom < OWNER_GRANT_WAIT_MS;
      if (awaitingGrant || pageHidden) return;
      const due = rows.filter(
        (row) =>
          !inFlight.has(row.uuid) &&
          !emailSendLeased(row, now, departed) &&
          (row.dispatch?.nextAttemptAt ?? 0) <= now &&
          !awaitsReplyTarget(row, rows)
      );
      // The journal also reserves each draft; unrelated drafts never share a
      // head-of-line queue. Limit concurrent HTTP work rather than ordering it.
      for (const row of due.slice(0, Math.max(0, 4 - inFlight.size))) {
        const task = dispatch(row).finally(() => {
          inFlight.delete(row.uuid);
          schedule();
        });
        inFlight.set(row.uuid, task);
        fireAndForget(task, 'email-outbox-attempt');
      }
    } finally {
      running = undefined;
      if (!disposed) {
        timer = setTimeout(
          schedule,
          rerun ? 0 : awaitingGrant ? OWNER_GRANT_POLL_MS : 1_000
        );
        rerun = false;
      }
    }
  }
  function wake() {
    // Never gate on navigator.onLine: native webviews can read offline while
    // the API is reachable and never fire `online`. Offline attempts fail fast
    // and back off through `nextAttemptAt`.
    if (disposed) return;
    if (timer !== undefined) clearTimeout(timer);
    if (running) rerun = true;
    else running = run();
    // Scan ownership ends before HTTP completes, so a newly approved message
    // can use a free slot while another request is slow. Await current work for
    // explicit callers; event-driven wakeups remain non-blocking.
    const completion = running.then(async () => {
      await Promise.allSettled([...inFlight.values()]);
    });
    return completion;
  }
  function schedule() {
    const completion = wake();
    if (completion) fireAndForget(completion, 'email-outbox');
  }
  const visibility = () => {
    if (document.visibilityState === 'visible') schedule();
  };
  const unsubscribe = options.journal.subscribe(schedule);
  window.addEventListener('online', schedule);
  document.addEventListener('visibilitychange', visibility);
  schedule();
  return {
    wake,
    dispose() {
      disposed = true;
      if (timer !== undefined) clearTimeout(timer);
      unsubscribe();
      window.removeEventListener('online', schedule);
      document.removeEventListener('visibilitychange', visibility);
      for (const controller of controllers) controller.abort();
      lifecycle.abort();
      owner.dispose();
    },
  };
}
