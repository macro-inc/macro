import { createCrossTabBus } from '@core/cross-tab/cross-tab-bus';
import { createTabLeaderSignal } from '@core/cross-tab/tab-leader';
import { createReconnectEffect } from '@macro-inc/collaboration/websocket';
import { queryClient } from '@queries/client';
import { ws } from '@service-connection/websocket';
import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import { subscribeGraphqlSoupReconnected } from '@service-storage/graphql-soup';
import { makeEventListener } from '@solid-primitives/event-listener';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
} from 'solid-js';
import { match, P } from 'ts-pattern';
import { calendarKeys } from '../keys';
import {
  calendarOccurrencesObserved,
  createCalendarOccurrenceQueryRange,
} from '../occurrences';
import { runCalendarBackfill } from './backfill';
import { useGraphqlCalendarHost } from './flag';
import { mapCalendarSyncStatus } from './map';
import { trackCalendarCreateSettlements } from './mutations';
import {
  beginCalendarSyncStatusSample,
  fetchCalendarOccurrencePage,
  latestCalendarSyncStatus,
  recordCalendarSyncStatus,
} from './range';
import {
  activeCalendarSyncController,
  type CalendarStaleReason,
  CalendarSyncController,
  setActiveCalendarSyncController,
} from './sync-controller';

const SYNCING_POLL_MS = 60_000;
const DAY_MS = 86_400_000;
/**
 * A tab hidden for less than this missed nothing: the gateway still delivers
 * `refresh_calendar` pokes to a hidden tab, and a dropped socket resyncs on
 * reconnect. Longer, the browser may have frozen the tab, so it resyncs.
 */
const VISIBLE_RESYNC_AFTER_HIDDEN_MS = 5 * 60_000;

type DeltaPassMessage = { tab: string; sentAt: number };

const THIS_TAB = crypto.randomUUID();

/**
 * Tells the browser's other tabs when this one schedules or starts a delta.
 * They share the cache, so its pass brings their views forward too and puts
 * off their fallback passes.
 */
const DELTA_PASSES = createCrossTabBus<DeltaPassMessage>({
  channelName: 'graphql-calendar-delta-pass',
  storageKey: 'macro.graphql-calendar-delta-pass',
  parse: (value) =>
    match(value)
      .with({ tab: P.string, sentAt: P.number }, ({ tab, sentAt }) => ({
        tab,
        sentAt,
      }))
      .otherwise(() => null),
});

/**
 * Reads the server's viewer-wide ingestion state. Viewports already in the
 * cache fetch nothing, so they never report it themselves. A read that ends
 * after its controller was retired (sign-out, another account) is dropped.
 */
async function refreshSyncStatus(owner: CalendarSyncController): Promise<void> {
  const now = Date.now();
  const range = createCalendarOccurrenceQueryRange(
    new Date(now),
    new Date(now + DAY_MS)
  );
  const sample = beginCalendarSyncStatusSample();
  const page = await fetchCalendarOccurrencePage({ ...range, first: 1 });
  const status = mapCalendarSyncStatus(page.syncStatus);
  if (activeCalendarSyncController() !== owner) return;
  const previous = latestCalendarSyncStatus();
  if (!recordCalendarSyncStatus(status, sample) || status === previous) return;
  await queryClient.invalidateQueries({
    queryKey: calendarKeys.occurrences._def,
  });
}

function startSyncStatusRefresh(owner: CalendarSyncController): void {
  refreshSyncStatus(owner).catch((error) => {
    console.warn('Calendar sync status refresh failed', error);
  });
}

/**
 * Keeps the cached calendar current while calendar reads use the cache:
 * pokes (`refresh_calendar`), reconnects, coming online, becoming visible
 * after a long hidden spell, and cache generation changes run a delta, with a slow poll while the
 * server is still syncing. Starting, and each of those except pokes, also
 * reads the server's sync status, so a reload whose viewports are all cached
 * still learns that a first import is running. While calendar events are on
 * screen, a delta also runs about 30 s after the last one in any tab of the
 * browser, so a change whose poke was lost shows within that. The cross-tab
 * leader also widens coverage in the background.
 */
/** Keeps the calendar cache in sync while `active`, i.e. once a user is signed in. */
export function useCalendarCache(active: Accessor<boolean>): void {
  const host = useGraphqlCalendarHost();
  const isLeader = createTabLeaderSignal('graphql-calendar-backfill:v1');
  const [generation, setGeneration] = createSignal(0);

  createEffect(() => {
    const cacheHost = host();
    if (!cacheHost || !active()) return;
    // A reset drops the covered months the backfill lane already filled.
    const controller = new CalendarSyncController(cacheHost, {
      onReset: () => setGeneration((value) => value + 1),
      onPassScheduled: () =>
        DELTA_PASSES.publish({ tab: THIS_TAB, sentAt: Date.now() }),
    });
    const unsubscribePasses = DELTA_PASSES.subscribe(({ tab }) => {
      if (tab !== THIS_TAB) controller.passRanElsewhere();
    });
    setActiveCalendarSyncController(controller);
    const resync = (reason: CalendarStaleReason) => {
      controller.markStale(reason);
      startSyncStatusRefresh(controller);
    };
    resync('start');
    controller.pollWhile(
      () =>
        document.visibilityState === 'visible' && calendarOccurrencesObserved()
    );
    const unsubscribeReconnect = subscribeGraphqlSoupReconnected(() =>
      resync('reconnect')
    );
    // Calendar pokes arrive on the connection gateway, which can drop and come
    // back while the Soup socket stays up: resync for its reconnect too.
    createReconnectEffect(ws, () => resync('reconnect'));
    const unsubscribeGeneration = cacheHost.onCacheGenerationChanged(() => {
      resync('generation');
      setGeneration((value) => value + 1);
    });
    const removeOnline = makeEventListener(window, 'online', () =>
      resync('online')
    );
    let hiddenAt =
      document.visibilityState === 'visible' ? undefined : Date.now();
    const removeVisibility = makeEventListener(
      document,
      'visibilitychange',
      () => {
        if (document.visibilityState !== 'visible') {
          hiddenAt ??= Date.now();
          return;
        }
        const hiddenFor = hiddenAt === undefined ? 0 : Date.now() - hiddenAt;
        hiddenAt = undefined;
        if (hiddenFor >= VISIBLE_RESYNC_AFTER_HIDDEN_MS) resync('visible');
      }
    );
    const poll = setInterval(() => {
      if (latestCalendarSyncStatus() !== CalendarSyncStatus.syncing) return;
      resync('syncing');
    }, SYNCING_POLL_MS);
    onCleanup(() => {
      unsubscribePasses();
      clearInterval(poll);
      removeVisibility();
      removeOnline();
      unsubscribeGeneration();
      unsubscribeReconnect();
      controller.dispose();
      if (activeCalendarSyncController() === controller) {
        setActiveCalendarSyncController(undefined);
      }
    });
  });

  // A paused host is out of reach here, and settles creates before it returns.
  const settling = createMemo<ReturnType<typeof host>>(
    (last) => host() ?? last
  );
  createEffect(() => {
    const cacheHost = settling();
    if (!cacheHost || !active()) return;
    onCleanup(trackCalendarCreateSettlements(cacheHost));
  });

  createEffect(() => {
    const cacheHost = host();
    if (!cacheHost || !active() || !isLeader()) return;
    generation();
    const abort = new AbortController();
    runCalendarBackfill(cacheHost, { signal: abort.signal }).catch((error) => {
      if (!abort.signal.aborted) {
        console.warn('Calendar backfill stopped', error);
      }
    });
    onCleanup(() => abort.abort());
  });
}
