import { anyAbortSignal } from '@core/util/abort-signal';
import { fireAndForget } from '@core/util/fireAndForget';
import { WebsocketEvent } from '@macro-inc/collaboration/websocket';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  type ConnectionGatewayWebsocket,
  type FromWebsocketMessage,
  ws,
} from '@service-connection/websocket';
import { readPendingEmailSends } from '@service-storage/email-send';
import type { PendingEmailSendsQuery } from '@service-storage/graphql/generated/graphql';
import { createSignal } from 'solid-js';
import { readEmailSendIntents, watchEmailSends } from './send-queue';

export type ServerEmailSend =
  PendingEmailSendsQuery['user']['pendingEmailSends']['attempts'][number];
const [serverEmailSends, setServerEmailSends] = createSignal<ServerEmailSend[]>(
  []
);
const [serverEmailSendsError, setError] = createSignal<string>();
const [hasMoreServerEmailSends, setHasMore] = createSignal(false);

export { hasMoreServerEmailSends, serverEmailSends, serverEmailSendsError };

let current: ReturnType<typeof createServerSendObserver> | undefined;
let owner: string | undefined;

export function setServerSendSession(accountId: string | undefined) {
  current?.dispose();
  current = undefined;
  owner = accountId;
  setServerEmailSends([]);
  setError(undefined);
  setHasMore(false);
  if (accountId) current = createServerSendObserver(accountId);
}
export const serverSendAccount = () => owner;
export const refreshServerEmailSends = async () => {
  await current?.refresh();
};
export const loadMoreServerEmailSends = async () => {
  await current?.more();
};

const MOVING_POLL_MS = 10_000;
// The relay can miss commits while the gateway socket stays open.
const RECOVERY_POLL_MS = 5 * 60_000;
const PUSH_REFRESH_WINDOW_MS = 1_000;

function fallbackDelay(rows: ServerEmailSend[], now: number) {
  let delay = Infinity;
  for (const { attempt } of rows) {
    if (attempt.status === 'SENDING') {
      delay = Math.min(delay, MOVING_POLL_MS);
      continue;
    }
    if (attempt.status !== 'ACCEPTED') continue;

    const dueAt = attempt.sendTime ? Date.parse(attempt.sendTime) : now;
    const untilDue = Number.isFinite(dueAt) ? dueAt - now : 0;
    delay = Math.min(delay, untilDue > 0 ? untilDue : MOVING_POLL_MS);
  }
  return delay;
}

/** Shared by the app shell, composers and status panel; never grants send authority. */
function createServerSendObserver(accountId: string) {
  let disposed = false;
  let needsRefresh = false;
  let recoverAt = Date.now() + RECOVERY_POLL_MS;
  let journalRead = 0;
  let localSends: number | undefined;
  let pages = 1;
  let running: Promise<void> | undefined;
  let rerun: Promise<void> | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pushTimer: ReturnType<typeof setTimeout> | undefined;
  let pushTraceparent: string | undefined;
  let rerunTraceparent: string | undefined;
  let controller: AbortController | undefined;
  async function load(span?: Span) {
    try {
      if (navigator.onLine === false) {
        needsRefresh = true;
        return;
      }
      needsRefresh = false;
      controller = new AbortController();
      const signal = anyAbortSignal([
        controller.signal,
        AbortSignal.timeout(15_000),
      ]);
      const collected = new Map<string, ServerEmailSend>();
      let after: string | undefined;
      for (let page = 0; page < pages; page++) {
        const read = () => readPendingEmailSends(after, signal);
        const result = await (span ? span.run(read) : read());
        if (disposed || result.id !== accountId) return;
        for (const row of result.pendingEmailSends.attempts)
          collected.set(`${row.linkId}:${row.attempt.attemptId}`, row);
        after = result.pendingEmailSends.nextCursor ?? undefined;
        if (!after) break;
      }
      if (disposed) return;
      setServerEmailSends([...collected.values()]);
      setHasMore(!!after);
      setError(undefined);
    } catch {
      needsRefresh = true;
      if (!disposed)
        setError(
          'Could not refresh server delivery status. Previously confirmed sends are preserved.'
        );
    } finally {
      running = undefined;
      recoverAt = Date.now() + RECOVERY_POLL_MS;
      scheduleFallback();
    }
  }
  /** Resolves after a read that started after this call, so callers see their change. */
  async function refresh(traceparent?: string): Promise<void> {
    if (disposed) return;
    if (running) {
      rerunTraceparent = traceparent ?? rerunTraceparent;
      rerun ??= (async () => {
        await running;
        const parent = rerunTraceparent;
        rerun = undefined;
        rerunTraceparent = undefined;
        await refresh(parent);
      })();
      return rerun;
    }
    if (timer !== undefined) clearTimeout(timer);
    // Defer load so its synchronous early-return cannot race this assignment.
    running = Promise.resolve().then(() => {
      if (traceparent) {
        return Telemetry.remoteContext(traceparent).run(() =>
          Telemetry.span('email.pending_sends.refresh', load)
        );
      }
      return load();
    });
    return running;
  }
  const wake = () => {
    if (!running) fireAndForget(refresh(), 'email-server-sends');
  };
  function scheduleFallback() {
    if (timer !== undefined) clearTimeout(timer);
    if (
      disposed ||
      running ||
      document.visibilityState !== 'visible' ||
      navigator.onLine === false
    ) {
      return;
    }

    const now = Date.now();
    timer = setTimeout(
      wake,
      Math.min(
        fallbackDelay(serverEmailSends(), now),
        Math.max(0, recoverAt - now)
      )
    );
  }

  const scheduleRefresh = () => {
    if (document.visibilityState !== 'visible' || navigator.onLine === false) {
      needsRefresh = true;
      return;
    }
    if (pushTimer !== undefined) clearTimeout(pushTimer);
    pushTimer = undefined;
    const parent = pushTraceparent;
    pushTraceparent = undefined;
    fireAndForget(refresh(parent), 'email-server-sends');
  };
  const onGatewayMessage = (
    _socket: ConnectionGatewayWebsocket,
    event: MessageEvent<FromWebsocketMessage>
  ) => {
    if (event.data?.type !== 'pending_email_sends_changed') return;
    pushTraceparent = event.data.trace?.traceparent ?? pushTraceparent;
    if (document.visibilityState !== 'visible' || navigator.onLine === false) {
      needsRefresh = true;
      return;
    }
    // A burst across providers or attempts needs one snapshot of loaded pages.
    pushTimer ??= setTimeout(() => {
      pushTimer = undefined;
      scheduleRefresh();
    }, PUSH_REFRESH_WINDOW_MS);
  };
  const availabilityChanged = () => {
    if (document.visibilityState === 'visible' && needsRefresh) {
      scheduleRefresh();
    } else {
      scheduleFallback();
    }
  };
  /** Sends queued by any tab of this browser; drafts share the journal and are ignored. */
  async function readLocalSends() {
    const read = ++journalRead;
    let count: number | undefined;
    try {
      count = (await readEmailSendIntents()).length;
    } catch {
      count = undefined;
    }
    if (disposed || read !== journalRead || count === localSends) return;
    const first = localSends === undefined;
    localSends = count;
    // The sign-in read is already under way, and showing a hidden tab reads.
    // A read already in flight may predate the change, so one more follows it.
    if (!first || count !== 0) scheduleRefresh();
  }
  const journalChanged = () =>
    fireAndForget(readLocalSends(), 'email-server-sends');
  const stopWatchingJournal = watchEmailSends(journalChanged);
  ws.addEventListener(WebsocketEvent.Message, onGatewayMessage);
  ws.addEventListener(WebsocketEvent.Open, scheduleRefresh);
  document.addEventListener('visibilitychange', availabilityChanged);
  window.addEventListener('online', availabilityChanged);
  journalChanged();
  scheduleRefresh();
  return {
    refresh,
    async more() {
      pages++;
      await refresh();
    },
    dispose() {
      disposed = true;
      controller?.abort();
      if (timer !== undefined) clearTimeout(timer);
      if (pushTimer !== undefined) clearTimeout(pushTimer);
      stopWatchingJournal();
      ws.removeEventListener(WebsocketEvent.Message, onGatewayMessage);
      ws.removeEventListener(WebsocketEvent.Open, scheduleRefresh);
      document.removeEventListener('visibilitychange', availabilityChanged);
      window.removeEventListener('online', availabilityChanged);
    },
  };
}
