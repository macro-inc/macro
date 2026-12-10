import type { CacheHost } from '@graphql-cache/index';
import { queryClient } from '@queries/client';
import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import { QueryObserver } from '@tanstack/solid-query';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calendarKeys } from '../../keys';
import {
  beginCalendarSyncStatusSample,
  type CalendarOccurrencePage,
  latestCalendarSyncStatus,
  recordCalendarSyncStatus,
} from '../range';
import { useCalendarCache } from '../use-calendar-cache';

const mocks = vi.hoisted(() => ({
  fetchPage: vi.fn(),
  invalidateQueries: vi.fn(async () => {}),
  markStale: vi.fn(),
  pollWhile: vi.fn(),
  passRanElsewhere: vi.fn(),
  controllerOptions: undefined as { onPassCompleted?: () => void } | undefined,
  trackCreates: vi.fn(),
  untrackCreates: vi.fn(),
  activeController: undefined as unknown,
  gatewayReconnect: undefined as (() => void) | undefined,
  generationChanged: undefined as (() => void) | undefined,
}));

// The status read stays out of the cache: it goes to the fetch-only client.
vi.mock('../network', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../network')>()),
  fetchUncached: async (
    _document: unknown,
    variables: { input: { first?: number } }
  ) => ({
    user: { calendarOccurrences: await mocks.fetchPage(variables.input) },
  }),
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  const client = new QueryClient();
  client.invalidateQueries = mocks.invalidateQueries;
  return { queryClient: client };
});
vi.mock('../flag', () => ({ useGraphqlCalendarHost: () => host }));
vi.mock('../sync-controller', () => ({
  CalendarSyncController: class {
    markStale = mocks.markStale;
    pollWhile = mocks.pollWhile;
    passRanElsewhere = mocks.passRanElsewhere;
    constructor(_host: unknown, options: { onPassCompleted?: () => void }) {
      mocks.controllerOptions = options;
    }
    dispose() {}
  },
  activeCalendarSyncController: () => mocks.activeController,
  setActiveCalendarSyncController: (controller: unknown) => {
    mocks.activeController = controller;
  },
}));
vi.mock('../mutations', () => ({
  trackCalendarCreateSettlements: mocks.trackCreates,
}));
vi.mock('../backfill', () => ({ runCalendarBackfill: vi.fn() }));
vi.mock('@core/cross-tab/tab-leader', () => ({
  createTabLeaderSignal: () => () => false,
}));
vi.mock('@service-connection/websocket', () => ({ ws: {} }));
vi.mock('@macro-inc/collaboration/websocket', () => ({
  createReconnectEffect: (_ws: unknown, callback: () => void) => {
    mocks.gatewayReconnect = callback;
  },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: vi.fn(),
  subscribeGraphqlSoupReconnected: () => () => {},
}));

const POLL_MS = 60_000;
type FakeHost = Pick<CacheHost, 'onCacheGenerationChanged'>;
const cacheHost = (): FakeHost => ({
  onCacheGenerationChanged: (listener) => {
    mocks.generationChanged = () =>
      listener({ storage: 'reset', queue: 'reset' });
    return () => {};
  },
});
const [host, setHost] = createSignal<FakeHost | undefined>(cacheHost());

const page = (
  syncStatus: CalendarOccurrencePage['syncStatus']
): CalendarOccurrencePage => ({
  nodes: [],
  hasNextPage: false,
  endCursor: null,
  syncStatus,
  watermark: [],
});

let dispose: (() => void) | undefined;
const mount = () => {
  dispose = createRoot((done) => {
    useCalendarCache(() => true);
    return done;
  });
};

beforeEach(() => {
  vi.useFakeTimers();
  mocks.trackCreates.mockReturnValue(mocks.untrackCreates);
  setHost(cacheHost());
  // The status is module state: every test starts from the default.
  recordCalendarSyncStatus(
    CalendarSyncStatus.ready,
    beginCalendarSyncStatusSample()
  );
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  mocks.activeController = undefined;
  vi.useRealTimers();
  vi.clearAllMocks();
});

describe('useCalendarCache sync status', () => {
  it('reads the status on load though every viewport is cached', async () => {
    mocks.fetchPage.mockResolvedValue(page('SYNCING'));
    mount();
    await vi.advanceTimersByTimeAsync(0);

    expect(mocks.fetchPage).toHaveBeenCalledTimes(1);
    expect(mocks.fetchPage).toHaveBeenCalledWith(
      expect.objectContaining({ first: 1 })
    );
    expect(latestCalendarSyncStatus()).toBe(CalendarSyncStatus.syncing);
    expect(mocks.invalidateQueries).toHaveBeenCalledWith({
      queryKey: calendarKeys.occurrences._def,
    });
  });

  it('polls while the server says syncing and stops once it is ready', async () => {
    mocks.fetchPage
      .mockResolvedValueOnce(page('SYNCING'))
      .mockResolvedValueOnce(page('SYNCING'))
      .mockResolvedValue(page('READY'));
    mount();
    await vi.advanceTimersByTimeAsync(0);
    expect(latestCalendarSyncStatus()).toBe(CalendarSyncStatus.syncing);

    await vi.advanceTimersByTimeAsync(POLL_MS);
    expect(mocks.fetchPage).toHaveBeenCalledTimes(2);
    expect(latestCalendarSyncStatus()).toBe(CalendarSyncStatus.syncing);

    await vi.advanceTimersByTimeAsync(POLL_MS);
    expect(mocks.fetchPage).toHaveBeenCalledTimes(3);
    expect(latestCalendarSyncStatus()).toBe(CalendarSyncStatus.ready);
    // Syncing, then ready: each change rereads the shown viewports once.
    expect(mocks.invalidateQueries).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(POLL_MS * 3);
    expect(mocks.fetchPage).toHaveBeenCalledTimes(3);
  });

  it('drops a status read that ends after its controller is retired', async () => {
    let answer: (value: CalendarOccurrencePage) => void = () => {};
    mocks.fetchPage.mockReturnValueOnce(
      new Promise<CalendarOccurrencePage>((resolve) => {
        answer = resolve;
      })
    );
    mount();
    await vi.advanceTimersByTimeAsync(0);
    dispose?.();
    dispose = undefined;

    answer(page('SYNCING'));
    await vi.advanceTimersByTimeAsync(0);
    expect(latestCalendarSyncStatus()).toBe(CalendarSyncStatus.ready);
    expect(mocks.invalidateQueries).not.toHaveBeenCalled();
  });

  it('reads it once however often the cache restarts', async () => {
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    await vi.advanceTimersByTimeAsync(0);

    // A cache that restarts twice a second for a minute.
    for (let restart = 0; restart < 120; restart += 1) {
      mocks.generationChanged?.();
      await vi.advanceTimersByTimeAsync(500);
    }

    expect(mocks.fetchPage).toHaveBeenCalledOnce();
    expect(mocks.markStale).toHaveBeenCalledTimes(121);
    expect(mocks.markStale).toHaveBeenLastCalledWith('generation');
  });

  it('reads it again on coming back online', async () => {
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.fetchPage).toHaveBeenCalledTimes(1);
    expect(mocks.invalidateQueries).not.toHaveBeenCalled();

    mocks.fetchPage.mockResolvedValue(page('SYNCING'));
    window.dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.fetchPage).toHaveBeenCalledTimes(2);
    expect(mocks.markStale).toHaveBeenCalledWith('online');
    expect(latestCalendarSyncStatus()).toBe(CalendarSyncStatus.syncing);
  });
});

describe('useCalendarCache while the cache starts', () => {
  it('syncs nothing until the engine has started, then starts once', async () => {
    let started!: () => void;
    const starting = new Promise<void>((resolve) => {
      started = resolve;
    });
    let open = false;
    setHost({
      ...cacheHost(),
      isReady: () => open,
      whenReady: () => starting,
    } as CacheHost);
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    await vi.advanceTimersByTimeAsync(0);
    window.dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.fetchPage).not.toHaveBeenCalled();
    expect(mocks.markStale).not.toHaveBeenCalled();

    open = true;
    started();
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.markStale.mock.calls).toEqual([['start']]);
    expect(mocks.fetchPage).toHaveBeenCalledOnce();
  });
});

describe('useCalendarCache on becoming visible', () => {
  let visibility: DocumentVisibilityState = 'visible';
  const show = async (state: DocumentVisibilityState) => {
    visibility = state;
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(0);
  };
  beforeEach(() => {
    visibility = 'visible';
    Object.defineProperty(document, 'visibilityState', {
      configurable: true,
      get: () => visibility,
    });
  });
  afterEach(() => {
    Reflect.deleteProperty(document, 'visibilityState');
  });

  it('resyncs nothing after a short hidden spell; pokes kept it current', async () => {
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    await vi.advanceTimersByTimeAsync(0);
    mocks.markStale.mockClear();

    await show('hidden');
    await vi.advanceTimersByTimeAsync(60_000);
    await show('visible');
    // A second visible event without hiding first changes nothing either.
    await show('visible');
    expect(mocks.markStale).not.toHaveBeenCalled();
    expect(mocks.fetchPage).toHaveBeenCalledOnce();
  });

  it('resyncs once after the tab was hidden for five minutes', async () => {
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    await vi.advanceTimersByTimeAsync(0);
    mocks.markStale.mockClear();

    await show('hidden');
    await vi.advanceTimersByTimeAsync(5 * 60_000);
    await show('visible');
    expect(mocks.markStale).toHaveBeenCalledExactlyOnceWith('visible');
    expect(mocks.fetchPage).toHaveBeenCalledTimes(2);

    await show('visible');
    expect(mocks.markStale).toHaveBeenCalledOnce();
  });

  it('resyncs when the gateway reconnects, however short the hidden spell', async () => {
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    await vi.advanceTimersByTimeAsync(0);
    mocks.markStale.mockClear();

    await show('hidden');
    mocks.gatewayReconnect?.();
    await show('visible');
    expect(mocks.markStale).toHaveBeenCalledExactlyOnceWith('reconnect');
  });

  it('counts a tab that mounts hidden as hidden since then', async () => {
    visibility = 'hidden';
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    await vi.advanceTimersByTimeAsync(5 * 60_000);
    mocks.markStale.mockClear();
    await show('visible');
    expect(mocks.markStale).toHaveBeenCalledExactlyOnceWith('visible');
  });
});

describe('useCalendarCache fallback pass', () => {
  let visibility: DocumentVisibilityState = 'visible';
  beforeEach(() => {
    visibility = 'visible';
    Object.defineProperty(document, 'visibilityState', {
      configurable: true,
      get: () => visibility,
    });
  });
  afterEach(() => {
    Reflect.deleteProperty(document, 'visibilityState');
    queryClient.clear();
  });

  it('asks for one only while the tab is visible and a view reads occurrences', () => {
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    const due = mocks.pollWhile.mock.lastCall?.[0] as () => boolean;
    expect(due()).toBe(false);

    const viewport = new QueryObserver(queryClient, {
      queryKey: calendarKeys.occurrences('viewer', undefined).queryKey,
      queryFn: async () => null,
    });
    const unobserve = viewport.subscribe(() => {});
    expect(due()).toBe(true);

    visibility = 'hidden';
    expect(due()).toBe(false);
    visibility = 'visible';
    unobserve();
    expect(due()).toBe(false);
  });

  it('tells other tabs of its passes, and hears theirs but not its own', () => {
    mocks.fetchPage.mockResolvedValue(page('READY'));
    mount();
    const storageKey = 'macro.graphql-calendar-delta-pass';
    const arrive = (newValue: string | null) =>
      window.dispatchEvent(
        new StorageEvent('storage', { key: storageKey, newValue })
      );
    const announce = mocks.controllerOptions?.onPassCompleted;
    expect(announce).toBeTypeOf('function');
    announce?.();
    const own = localStorage.getItem(storageKey);
    expect(JSON.parse(own ?? 'null')).toEqual({
      tab: expect.any(String),
      sentAt: expect.any(Number),
    });

    arrive(own);
    expect(mocks.passRanElsewhere).not.toHaveBeenCalled();
    arrive(JSON.stringify({ tab: 'another-tab', sentAt: 1 }));
    expect(mocks.passRanElsewhere).toHaveBeenCalledOnce();
  });
});

it('keeps hearing creates settle while the cache is paused', () => {
  mocks.fetchPage.mockResolvedValue(page('READY'));
  const paused = host();
  mount();
  expect(mocks.trackCreates).toHaveBeenCalledExactlyOnceWith(paused);

  setHost(undefined);
  expect(mocks.untrackCreates).not.toHaveBeenCalled();
  setHost(paused);
  expect(mocks.trackCreates).toHaveBeenCalledOnce();

  const next = cacheHost();
  setHost(next);
  expect(mocks.untrackCreates).toHaveBeenCalledOnce();
  expect(mocks.trackCreates).toHaveBeenLastCalledWith(next);
});
