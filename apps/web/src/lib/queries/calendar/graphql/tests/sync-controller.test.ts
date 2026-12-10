import { StaleCacheAuthorityError } from '@graphql-cache/authority';
import { normalizedCacheExchange } from '@graphql-cache/exchange/normalized-cache-exchange';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import type {
  CalendarCommitArgs,
  CalendarFreshness,
  CalendarRangeCacheResult,
} from '@graphql-cache/index';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { type Span, Telemetry } from '@macro-inc/observability';
import { CalendarsDocument } from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { createClient, fetchExchange } from '@urql/core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { recordCalendarDirectAnswer } from '../readiness';
import {
  type CalendarChangesPage,
  CalendarSyncController,
  type CalendarSyncControllerOptions,
  DELTA_RETRY_BASE_MS,
  DELTA_RETRY_MAX_MS,
  FALLBACK_DELTA_MS,
  MAX_DELTA_RETRIES,
  refetchCalendarList,
} from '../sync-controller';
import { graphqlEvent, graphqlOccurrence } from './fixtures';

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: vi.fn(),
}));

it('refreshes the calendar list while the visible list is reading the cache', async () => {
  const cacheReadStarted = Promise.withResolvers<void>();
  const finishCacheRead = Promise.withResolvers<void>();
  const emptyList = { user: { id: 'viewer', calendars: [] } };
  const discoveredList = {
    user: { id: 'viewer', calendars: [{ id: 'new-calendar' }] },
  };
  const host = createNoopCacheHost();
  const read = vi.spyOn(host, 'readQuery').mockImplementation(async () => {
    cacheReadStarted.resolve();
    await finishCacheRead.promise;
    return { kind: 'hit', data: emptyList };
  });
  const write = vi.spyOn(host, 'writeQuery');
  const fetch = vi.fn(async () => Response.json({ data: discoveredList }));
  const client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [normalizedCacheExchange(host), fetchExchange],
    fetch,
  });
  vi.mocked(getGraphqlSoupClient).mockReturnValue(client);

  const visible = client.query(CalendarsDocument, {}).toPromise();
  await cacheReadStarted.promise;
  const refreshed = refetchCalendarList();
  finishCacheRead.resolve();

  await expect(refreshed).resolves.toEqual(discoveredList);
  await expect(visible).resolves.toMatchObject({ data: emptyList });
  expect(read).toHaveBeenCalledOnce();
  expect(fetch).toHaveBeenCalledOnce();
  expect(write).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ data: discoveredList })
  );
});

const syncState = (
  watermark: Array<{ linkId: string; seq: string }> | null,
  freshness: CalendarFreshness = 'fresh'
): CalendarRangeCacheResult => ({
  kind: 'range',
  revision: '1' as never,
  occurrenceKeys: [],
  gaps: [],
  freshness,
  uncertainEventKeys: [],
  optimistic: false,
  watermark,
});

const changes = (
  overrides: Partial<CalendarChangesPage> = {}
): CalendarChangesPage => ({
  events: [],
  deletedEventIds: [],
  calendars: [],
  deletedCalendarIds: [],
  newWatermark: [{ linkId: 'link-1', seq: '5' }],
  hasMore: false,
  resetRequired: false,
  ...overrides,
});

/** Records the attributes of each span the controller opens. */
function recordSpans() {
  const spans: {
    name: string;
    attributes: Record<string, unknown>;
    errors: unknown[];
  }[] = [];
  vi.spyOn(Telemetry, 'span').mockImplementation(((
    name: string,
    run: (span: Pick<Span, 'setAttr' | 'error'>) => unknown
  ) => {
    const recorded = {
      name,
      attributes: {} as Record<string, unknown>,
      errors: [] as unknown[],
    };
    spans.push(recorded);
    return run({
      setAttr: (key: string, value: unknown) => {
        recorded.attributes[key] = value;
      },
      error: (error: unknown) => {
        recorded.errors.push(error);
      },
    } as Pick<Span, 'setAttr' | 'error'>);
  }) as unknown as typeof Telemetry.span);
  return spans;
}

function setup(
  pages: CalendarChangesPage[],
  watermark: Array<{ linkId: string; seq: string }> | null = [
    { linkId: 'link-1', seq: '1' },
    { linkId: 'link-2', seq: '7' },
  ],
  options: Pick<
    CalendarSyncControllerOptions,
    'onPassCompleted' | 'fallbackOffsetMs'
  > = {}
) {
  const host = {
    calendarRange: vi.fn(async () => syncState(watermark)),
    calendarCommit: vi.fn(async (_commit: CalendarCommitArgs) => ({
      kind: 'committed' as const,
      revision: '2' as never,
      changed: [],
    })),
  };
  const fetchChanges = vi.fn(async () => {
    const page = pages.shift();
    if (!page) throw new Error('unexpected delta page');
    return page;
  });
  const refetchCalendars = vi.fn(async () => undefined);
  const controller = new CalendarSyncController(host, {
    fetchChanges,
    refetchCalendars,
    debounceMs: 50,
    fallbackOffsetMs: () => 0,
    ...options,
  });
  return { host, fetchChanges, refetchCalendars, controller };
}

describe('CalendarSyncController', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('runs the requested new-generation pass after an old commit is rejected', async () => {
    const { host, fetchChanges, controller } = setup([changes()]);
    const started = Promise.withResolvers<void>();
    const first = Promise.withResolvers<CalendarChangesPage>();
    fetchChanges.mockImplementationOnce(() => {
      started.resolve();
      return first.promise;
    });
    host.calendarCommit.mockRejectedValueOnce(new StaleCacheAuthorityError());
    const running = controller.runDelta();
    await started.promise;
    const rerun = controller.runDelta();
    first.resolve(changes());
    await Promise.all([running, rerun]);
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    expect(host.calendarCommit).toHaveBeenCalledTimes(2);
    controller.dispose();
  });

  it('preserves the delta request generation through a later index commit', async () => {
    const { host, fetchChanges, controller } = setup([]);
    const entered = Promise.withResolvers<void>();
    const response = Promise.withResolvers<CalendarChangesPage>();
    fetchChanges.mockImplementationOnce(() => {
      entered.resolve();
      return response.promise;
    });
    const generation = cacheSessionGeneration.capture();
    const syncing = controller.runDelta();
    await entered.promise;
    await cacheSessionGeneration.transition(async () => {});
    response.resolve(changes());
    await syncing;
    expect(host.calendarCommit).toHaveBeenCalledWith(
      expect.anything(),
      generation
    );
    controller.dispose();
  });

  it('replaces changed events, deletes removals, and advances the watermark', async () => {
    const { host, fetchChanges, refetchCalendars, controller } = setup([
      changes({
        events: [
          {
            event: graphqlEvent(),
            occurrences: [graphqlOccurrence()],
          },
        ],
        deletedEventIds: ['event-2'],
        deletedCalendarIds: ['calendar-9'],
      }),
    ]);

    await controller.runDelta();

    expect(fetchChanges).toHaveBeenCalledWith([
      { linkId: 'link-1', seq: '1' },
      { linkId: 'link-2', seq: '7' },
    ]);
    expect(host.calendarCommit).toHaveBeenCalledWith(
      {
        replacedEvents: [
          {
            eventKey: 'GraphqlCalendarEvent:event-1',
            occurrenceKeys: [
              'GraphqlCalendarOccurrence:event-1:2026-10-06T09:00:00+00:00',
            ],
          },
        ],
        deletedEventKeys: ['GraphqlCalendarEvent:event-2'],
        deletedCalendarKeys: ['GraphqlCalendar:calendar-9'],
        removedLinkIds: ['link-2'],
        watermark: {
          kind: 'advance',
          since: [
            { linkId: 'link-1', seq: '1' },
            { linkId: 'link-2', seq: '7' },
          ],
          to: [{ linkId: 'link-1', seq: '5' }],
        },
        freshness: 'fresh',
      },
      expect.any(String)
    );
    expect(refetchCalendars).toHaveBeenCalledTimes(1);
  });

  it('follows hasMore from each page watermark and marks fresh at the end', async () => {
    const { host, fetchChanges, refetchCalendars, controller } = setup(
      [
        changes({
          hasMore: true,
          newWatermark: [{ linkId: 'link-1', seq: '3' }],
        }),
        changes({ newWatermark: [{ linkId: 'link-1', seq: '6' }] }),
      ],
      [{ linkId: 'link-1', seq: '1' }]
    );

    await controller.runDelta();

    expect(fetchChanges.mock.calls).toEqual([
      [[{ linkId: 'link-1', seq: '1' }]],
      [[{ linkId: 'link-1', seq: '3' }]],
    ]);
    const commits = host.calendarCommit.mock.calls.map(([commit]) => commit);
    expect(commits[0]).not.toHaveProperty('freshness');
    expect(commits[0]?.watermark).toEqual({
      kind: 'advance',
      since: [{ linkId: 'link-1', seq: '1' }],
      to: [{ linkId: 'link-1', seq: '3' }],
    });
    expect(commits[1]).toMatchObject({
      freshness: 'fresh',
      watermark: {
        kind: 'advance',
        since: [{ linkId: 'link-1', seq: '3' }],
        to: [{ linkId: 'link-1', seq: '6' }],
      },
    });
    expect(refetchCalendars).not.toHaveBeenCalled();
  });

  it('commits a pass that finds nothing new only once a notice is outstanding', async () => {
    const unchanged = changes({
      newWatermark: [
        { linkId: 'link-2', seq: '7' },
        { linkId: 'link-1', seq: '1' },
      ],
    });
    const { host, refetchCalendars, controller } = setup([
      unchanged,
      unchanged,
    ]);

    await controller.runDelta();
    controller.noticeChange();
    await controller.runDelta();

    expect(host.calendarCommit).toHaveBeenCalledTimes(1);
    expect(refetchCalendars).not.toHaveBeenCalled();
    expect(controller.caughtUp()).toBe(true);
  });

  it('commits a pass with nothing new while the cache is not yet fresh', async () => {
    const watermark = [{ linkId: 'link-1', seq: '5' }];
    const { host, controller } = setup([changes()], watermark);
    host.calendarRange.mockResolvedValueOnce(syncState(watermark, 'unknown'));

    await controller.runDelta();

    expect(host.calendarCommit).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        freshness: 'fresh',
        watermark: { kind: 'advance', since: watermark, to: watermark },
      }),
      expect.anything()
    );
  });

  it('resets the cache with the server watermark when required', async () => {
    const { host, refetchCalendars, controller } = setup([
      changes({
        resetRequired: true,
        newWatermark: [{ linkId: 'link-3', seq: '40' }],
      }),
    ]);

    await controller.runDelta();

    expect(host.calendarCommit).toHaveBeenCalledTimes(1);
    expect(host.calendarCommit).toHaveBeenCalledWith(
      {
        reset: true,
        watermark: { kind: 'merge', links: [{ linkId: 'link-3', seq: '40' }] },
      },
      expect.any(String)
    );
    expect(refetchCalendars).toHaveBeenCalledTimes(1);
  });

  it('skips the delta until a page fetch establishes a watermark', async () => {
    const { host, fetchChanges, controller } = setup([], null);
    await controller.runDelta();
    expect(fetchChanges).not.toHaveBeenCalled();
    expect(host.calendarCommit).not.toHaveBeenCalled();
  });

  it('keeps rows cached with no inbox while the server still lists none', async () => {
    const { host, fetchChanges, refetchCalendars, controller } = setup(
      [changes({ newWatermark: [] })],
      []
    );
    await controller.runDelta();
    expect(fetchChanges).toHaveBeenCalledExactlyOnceWith([]);
    expect(host.calendarCommit).not.toHaveBeenCalled();
    expect(refetchCalendars).not.toHaveBeenCalled();
  });

  it('resets rows cached with no inbox once the server lists one', async () => {
    const spans = recordSpans();
    const { host, fetchChanges, refetchCalendars, controller } = setup(
      [changes({ newWatermark: [{ linkId: 'link-9', seq: '12' }] })],
      []
    );
    await controller.runDelta();
    expect(fetchChanges).toHaveBeenCalledExactlyOnceWith([]);
    expect(host.calendarCommit).toHaveBeenCalledExactlyOnceWith(
      {
        reset: true,
        watermark: { kind: 'merge', links: [{ linkId: 'link-9', seq: '12' }] },
      },
      expect.any(String)
    );
    expect(refetchCalendars).toHaveBeenCalledOnce();
    expect(spans.at(-1)).toMatchObject({
      name: 'calendar.delta_sync',
      attributes: {
        'calendar.delta.reset': 'first_link',
        'calendar.delta.links': 0,
      },
    });
  });

  it('tells its owner when a delta dropped the cached calendar', async () => {
    const onReset = vi.fn();
    const host = {
      calendarRange: vi.fn(async () => syncState([])),
      calendarCommit: vi.fn(async () => ({
        kind: 'committed' as const,
        revision: '2' as never,
        changed: [],
      })),
    };
    const controller = new CalendarSyncController(host, {
      fetchChanges: async () =>
        changes({ newWatermark: [{ linkId: 'link-9', seq: '12' }] }),
      refetchCalendars: async () => undefined,
      onReset,
    });
    await controller.runDelta();
    expect(onReset).toHaveBeenCalledOnce();
    controller.dispose();
  });

  it('marks a failed pass on its span', async () => {
    const spans = recordSpans();
    const { fetchChanges, controller } = setup([]);
    fetchChanges.mockRejectedValueOnce(new Error('offline'));
    await expect(controller.runDelta()).rejects.toThrow('offline');
    expect(spans.at(-1)?.errors).toHaveLength(1);
    expect(spans.at(-1)?.attributes['calendar.delta.links']).toBe(2);
    controller.dispose();
  });

  it('names a reset for a link the cache never tracked', async () => {
    const spans = recordSpans();
    const { controller } = setup([
      changes({
        resetRequired: true,
        newWatermark: [
          { linkId: 'link-1', seq: '5' },
          { linkId: 'link-3', seq: '40' },
        ],
      }),
    ]);
    await controller.runDelta();
    expect(spans.at(-1)?.attributes).toMatchObject({
      'calendar.delta.reset': 'new_link',
      'calendar.delta.pages': 1,
    });
  });

  it('names a reset past the server retention', async () => {
    const spans = recordSpans();
    const { controller } = setup(
      [
        changes({
          resetRequired: true,
          newWatermark: [{ linkId: 'link-1', seq: '90' }],
        }),
      ],
      [{ linkId: 'link-1', seq: '1' }]
    );
    await controller.runDelta();
    expect(spans.at(-1)?.attributes).toMatchObject({
      'calendar.delta.reset': 'retention',
    });
  });

  it('debounces pokes into one run', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    controller.markStale('poke');
    controller.markStale('poke');
    controller.markStale('reconnect');
    await vi.advanceTimersByTimeAsync(49);
    expect(fetchChanges).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    await vi.runAllTimersAsync();
    expect(fetchChanges).toHaveBeenCalledTimes(1);
  });

  it('runs once more for a request made during a run', async () => {
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const { fetchChanges, controller } = setup([changes(), changes()]);
    fetchChanges.mockImplementationOnce(async () => {
      await gate;
      return changes();
    });
    const first = controller.runDelta();
    const second = controller.runDelta();
    expect(second).toBe(first);
    release();
    await first;
    expect(fetchChanges).toHaveBeenCalledTimes(2);
  });

  it('schedules another run when the page cap leaves changes behind', async () => {
    const pages = Array.from({ length: 51 }, (_, index) =>
      changes({
        newWatermark: [{ linkId: 'link-1', seq: String(index + 2) }],
        hasMore: index < 50,
      })
    );
    const { host, fetchChanges, controller } = setup(pages, [
      { linkId: 'link-1', seq: '1' },
    ]);
    await controller.runDelta();
    expect(fetchChanges).toHaveBeenCalledTimes(50);
    expect(
      host.calendarCommit.mock.calls.at(-1)?.[0].freshness
    ).toBeUndefined();
    await vi.runAllTimersAsync();
    expect(fetchChanges).toHaveBeenCalledTimes(51);
    expect(host.calendarCommit.mock.calls.at(-1)?.[0]).toMatchObject({
      watermark: {
        kind: 'advance',
        to: [{ linkId: 'link-1', seq: '52' }],
      },
      freshness: 'fresh',
    });
  });

  it('stops scheduling after disposal', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    controller.markStale('poke');
    controller.dispose();
    await vi.runAllTimersAsync();
    await controller.runDelta();
    expect(fetchChanges).not.toHaveBeenCalled();
  });
});

describe('CalendarSyncController fallback pass', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  const triggers = (spans: ReturnType<typeof recordSpans>) =>
    spans.map((span) => span.attributes['calendar.delta.trigger']);

  it('runs a pass once the last one is a fallback interval old, while due', async () => {
    const spans = recordSpans();
    const { fetchChanges, controller } = setup([changes(), changes()]);
    controller.pollWhile(() => true);
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS - 1);
    expect(fetchChanges).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1 + 50);
    expect(fetchChanges).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS + 50);
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    expect(triggers(spans)).toEqual(['fallback', 'fallback']);
    controller.dispose();
  });

  it('puts the fallback off after a notice runs a pass', async () => {
    const spans = recordSpans();
    const { fetchChanges, controller } = setup([changes(), changes()]);
    controller.pollWhile(() => true);
    await vi.advanceTimersByTimeAsync(20_000);
    await controller.runDelta();
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS - 1);
    expect(fetchChanges).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(1 + 50);
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    expect(triggers(spans)).toEqual(['notice', 'fallback']);
    controller.dispose();
  });

  it('runs no pass while not due, and one a fallback interval after it is', async () => {
    let due = false;
    const { fetchChanges, controller } = setup([changes()]);
    controller.pollWhile(() => due);
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS * 3);
    expect(fetchChanges).not.toHaveBeenCalled();
    due = true;
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS + 50);
    expect(fetchChanges).toHaveBeenCalledOnce();
    controller.dispose();
  });

  it('runs no fallback pass after disposal', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    controller.pollWhile(() => true);
    controller.dispose();
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS * 2);
    expect(fetchChanges).not.toHaveBeenCalled();
  });

  it('records what started each pass, including one run again for a request', async () => {
    const spans = recordSpans();
    const gate = Promise.withResolvers<void>();
    const { fetchChanges, controller } = setup([changes()]);
    fetchChanges.mockImplementationOnce(async () => {
      await gate.promise;
      return changes();
    });
    controller.markStale('reconnect');
    await vi.advanceTimersByTimeAsync(50);
    const joined = controller.runDelta();
    gate.resolve();
    await joined;
    expect(triggers(spans)).toEqual(['reconnect', 'notice']);
    controller.dispose();
  });

  it('puts the fallback off a full interval when another tab completes a pass', async () => {
    const { fetchChanges, controller } = setup([changes(), changes()]);
    controller.pollWhile(() => true);
    await controller.runDelta();
    await vi.advanceTimersByTimeAsync(20_000);
    controller.passRanElsewhere();
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS - 1);
    expect(fetchChanges).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(1 + 50);
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    controller.dispose();
  });

  it("runs its own fallback while it holds a notice another tab's pass did not cover", async () => {
    const { fetchChanges, controller } = setup([changes(), changes()]);
    controller.pollWhile(() => true);
    await controller.runDelta();
    controller.noticeChange();
    await vi.advanceTimersByTimeAsync(20_000);
    controller.passRanElsewhere();
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS - 20_000 + 50);
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    controller.dispose();
  });

  it('runs its own fallback after its passes failed, whatever other tabs run', async () => {
    const { fetchChanges, controller } = setup([]);
    fetchChanges.mockRejectedValue(new Error('offline'));
    controller.pollWhile(() => true);
    await expect(controller.runDelta()).rejects.toThrow('offline');
    const lastRetry = DELTA_RETRY_BASE_MS * (2 ** MAX_DELTA_RETRIES - 1);
    await vi.advanceTimersByTimeAsync(lastRetry + 10_000);
    const failed = fetchChanges.mock.calls.length;
    controller.passRanElsewhere();
    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS - 10_000 + 50);
    expect(fetchChanges).toHaveBeenCalledTimes(failed + 1);
    controller.dispose();
  });

  it('runs one fallback pass per interval across tabs that hear of each other', async () => {
    const tabs: ReturnType<typeof setup>[] = [];
    const announceFrom = (index: number) => () => {
      for (const [other, tab] of tabs.entries())
        if (other !== index) tab.controller.passRanElsewhere();
    };
    const pages = () => Array.from({ length: 5 }, () => changes());
    tabs.push(
      setup(pages(), undefined, {
        fallbackOffsetMs: () => 0,
        onPassCompleted: announceFrom(0),
      }),
      setup(pages(), undefined, {
        fallbackOffsetMs: () => 1_000,
        onPassCompleted: announceFrom(1),
      })
    );
    for (const tab of tabs) {
      tab.controller.pollWhile(() => true);
      await tab.controller.runDelta();
    }

    await vi.advanceTimersByTimeAsync(FALLBACK_DELTA_MS * 3 + 1_000);

    expect(tabs.map((tab) => tab.fetchChanges.mock.calls.length)).toEqual([
      4, 1,
    ]);
    for (const tab of tabs) tab.controller.dispose();
  });

  it('tells other tabs of each pass that read the server, and of no failed one', async () => {
    const onPassCompleted = vi.fn();
    const { fetchChanges, controller } = setup(
      [changes(), changes()],
      undefined,
      { onPassCompleted }
    );
    controller.markStale('reconnect');
    await vi.advanceTimersByTimeAsync(50);
    await controller.runDelta();
    expect(onPassCompleted).toHaveBeenCalledTimes(2);
    fetchChanges.mockRejectedValueOnce(new Error('offline'));
    await expect(controller.runDelta()).rejects.toThrow('offline');
    expect(onPassCompleted).toHaveBeenCalledTimes(2);
    controller.dispose();
  });
});

describe('CalendarSyncController while its passes fail', () => {
  const restarted = new Error('cache coordinator transport restarted');

  beforeEach(() => {
    vi.useFakeTimers();
    vi.spyOn(console, 'warn').mockImplementation(() => {});
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('holds the signals of a cache that keeps restarting until each backoff ends', async () => {
    const { host, controller } = setup([]);
    host.calendarRange.mockRejectedValue(restarted);

    // A generation change every second, as a reconnect loop sends them.
    for (let second = 0; second < 60; second += 1) {
      controller.markStale('generation');
      await vi.advanceTimersByTimeAsync(1_000);
    }

    // Passes at 0, 2, 6 and 14 s (the retries), then 30 s: the backoff
    // doubles past the retries, up to its cap.
    expect(host.calendarRange).toHaveBeenCalledTimes(5);
    await vi.advanceTimersByTimeAsync(DELTA_RETRY_MAX_MS);
    expect(host.calendarRange).toHaveBeenCalledTimes(6);
    controller.dispose();
  });

  it('holds a signal that arrived during a pass that then failed', async () => {
    const { host, controller } = setup([changes()]);
    const failing = Promise.withResolvers<never>();
    host.calendarRange.mockImplementationOnce(() => failing.promise);

    const pass = controller.runDelta().catch((error: unknown) => error);
    controller.markStale('reconnect');
    await vi.advanceTimersByTimeAsync(20);
    failing.reject(restarted);
    await expect(pass).resolves.toBe(restarted);

    await vi.advanceTimersByTimeAsync(DELTA_RETRY_BASE_MS - 100);
    expect(host.calendarRange).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(200);
    expect(host.calendarRange).toHaveBeenCalledTimes(2);
    controller.dispose();
  });

  it('runs a signal the backoff held soon after a pass succeeds', async () => {
    const { host, controller } = setup([changes(), changes()]);
    host.calendarRange.mockRejectedValueOnce(restarted);
    await expect(controller.runDelta()).rejects.toBe(restarted);

    // A poke runs a pass at once; a reconnect during it waits on the backoff
    // only until the pass ends it.
    const pass = controller.runDelta();
    controller.markStale('reconnect');
    await pass;
    await vi.advanceTimersByTimeAsync(300);

    expect(host.calendarRange).toHaveBeenCalledTimes(3);
    controller.dispose();
  });

  it('runs a pass soon after coming online, whatever the backoff', async () => {
    const { host, fetchChanges, controller } = setup([changes()]);
    host.calendarRange.mockRejectedValueOnce(new Error('offline'));
    await expect(controller.runDelta()).rejects.toThrow('offline');

    controller.markStale('online');
    await vi.advanceTimersByTimeAsync(50);

    expect(fetchChanges).toHaveBeenCalledOnce();
    controller.dispose();
  });
});

describe('CalendarSyncController catching up a read', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('lets a synced cache answer without another delta', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    await controller.runDelta();

    await expect(controller.catchUp()).resolves.toBe('current');
    expect(fetchChanges).toHaveBeenCalledOnce();
    controller.dispose();
  });

  it('keeps a cache no direct read overtook answering after a failed delta', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    await controller.runDelta();
    fetchChanges.mockRejectedValueOnce(new Error('offline'));
    await expect(controller.runDelta()).rejects.toThrow('offline');

    expect(controller.caughtUp()).toBe(true);
    await expect(controller.catchUp()).resolves.toBe('current');
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    controller.dispose();
  });

  it('reads as behind after a change notice whose delta failed, until a delta reads the server', async () => {
    const { fetchChanges, controller } = setup([changes(), changes()]);
    await controller.runDelta();
    controller.noticeChange();
    fetchChanges.mockRejectedValueOnce(new Error('offline'));
    await expect(controller.runDelta()).rejects.toThrow('offline');

    expect(controller.caughtUp()).toBe(false);
    await expect(controller.catchUp()).resolves.toBe('behind');

    await vi.advanceTimersByTimeAsync(DELTA_RETRY_BASE_MS);
    expect(fetchChanges).toHaveBeenCalledTimes(3);
    await expect(controller.catchUp()).resolves.toBe('current');
    controller.dispose();
  });

  it('runs a joined pass again when it read the server before a change notice', async () => {
    const { fetchChanges, controller } = setup([changes(), changes()]);
    const started = Promise.withResolvers<void>();
    const first = Promise.withResolvers<CalendarChangesPage>();
    fetchChanges.mockImplementationOnce(() => {
      started.resolve();
      return first.promise;
    });
    const running = controller.runDelta();
    await started.promise;
    controller.noticeChange();
    const read = controller.catchUp();
    first.resolve(changes());

    await expect(read).resolves.toBe('held');
    await running;
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    expect(controller.caughtUp()).toBe(true);
    controller.dispose();
  });

  it('runs one delta before answering after the server showed a viewport', async () => {
    const { fetchChanges, controller } = setup([changes(), changes()]);
    await controller.runDelta();
    recordCalendarDirectAnswer();

    expect(controller.caughtUp()).toBe(false);
    await expect(controller.catchUp()).resolves.toBe('held');
    await expect(controller.catchUp()).resolves.toBe('current');
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    controller.dispose();
  });

  it('runs a joined pass again when it read the server before the direct answer', async () => {
    const { fetchChanges, controller } = setup([changes(), changes()]);
    const started = Promise.withResolvers<void>();
    const first = Promise.withResolvers<CalendarChangesPage>();
    fetchChanges.mockImplementationOnce(() => {
      started.resolve();
      return first.promise;
    });
    const running = controller.runDelta();
    await started.promise;
    recordCalendarDirectAnswer();
    const read = controller.catchUp();
    first.resolve(changes());

    await expect(read).resolves.toBe('held');
    await running;
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    expect(controller.caughtUp()).toBe(true);
    controller.dispose();
  });

  it('joins a pass without another when it reads the server after the direct answer', async () => {
    const { host, fetchChanges, controller } = setup([changes()]);
    const state = Promise.withResolvers<CalendarRangeCacheResult>();
    host.calendarRange.mockImplementationOnce(() => state.promise);
    const running = controller.runDelta();
    recordCalendarDirectAnswer();
    const read = controller.catchUp();
    state.resolve(
      syncState([
        { linkId: 'link-1', seq: '1' },
        { linkId: 'link-2', seq: '7' },
      ])
    );

    await expect(read).resolves.toBe('held');
    await running;
    expect(fetchChanges).toHaveBeenCalledOnce();
    controller.dispose();
  });

  it('reads as behind when the delta stops at the page cap', async () => {
    const pages = Array.from({ length: 51 }, (_, index) =>
      changes({
        newWatermark: [{ linkId: 'link-1', seq: String(index + 2) }],
        hasMore: index < 50,
      })
    );
    const { fetchChanges, controller } = setup(pages, [
      { linkId: 'link-1', seq: '1' },
    ]);
    recordCalendarDirectAnswer();

    await expect(controller.catchUp()).resolves.toBe('behind');
    expect(fetchChanges).toHaveBeenCalledTimes(50);
    await vi.runAllTimersAsync();
    expect(fetchChanges).toHaveBeenCalledTimes(51);
    await expect(controller.catchUp()).resolves.toBe('current');
    controller.dispose();
  });

  it('reads as behind after a failed delta until its retry succeeds', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    fetchChanges.mockRejectedValueOnce(new Error('owner handoff'));
    recordCalendarDirectAnswer();
    await expect(controller.runDelta()).rejects.toThrow('owner handoff');

    await expect(controller.catchUp()).resolves.toBe('behind');
    expect(fetchChanges).toHaveBeenCalledOnce();

    await vi.advanceTimersByTimeAsync(DELTA_RETRY_BASE_MS);
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    await expect(controller.catchUp()).resolves.toBe('current');
    controller.dispose();
  });

  it('labels a read that joins the scheduled retry as retried', async () => {
    const { fetchChanges, controller } = setup([]);
    fetchChanges.mockRejectedValueOnce(new Error('owner handoff'));
    recordCalendarDirectAnswer();
    await expect(controller.runDelta()).rejects.toThrow('owner handoff');
    const retried = Promise.withResolvers<CalendarChangesPage>();
    fetchChanges.mockImplementationOnce(() => retried.promise);

    await vi.advanceTimersByTimeAsync(DELTA_RETRY_BASE_MS);
    const read = controller.catchUp();
    retried.resolve(changes());

    await expect(read).resolves.toBe('retried');
    controller.dispose();
  });

  it('retries a failed delta from a read once its backoff has passed', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    fetchChanges.mockRejectedValueOnce(new Error('owner handoff'));
    recordCalendarDirectAnswer();
    await expect(controller.runDelta()).rejects.toThrow('owner handoff');
    // A hidden tab can hold the retry timer past its time.
    vi.setSystemTime(Date.now() + DELTA_RETRY_BASE_MS);

    await expect(controller.catchUp()).resolves.toBe('retried');
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    await vi.runAllTimersAsync();
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    controller.dispose();
  });

  it('stops retrying with backoff after a few failed deltas', async () => {
    const { fetchChanges, controller } = setup([]);
    fetchChanges.mockRejectedValue(new Error('owner handoff'));
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    recordCalendarDirectAnswer();
    await expect(controller.runDelta()).rejects.toThrow('owner handoff');

    let waited = 0;
    for (let retry = 1; retry <= MAX_DELTA_RETRIES; retry += 1) {
      const delay = DELTA_RETRY_BASE_MS * 2 ** (retry - 1);
      await vi.advanceTimersByTimeAsync(delay - 1);
      expect(fetchChanges).toHaveBeenCalledTimes(retry);
      await vi.advanceTimersByTimeAsync(1);
      expect(fetchChanges).toHaveBeenCalledTimes(retry + 1);
      waited += delay;
    }
    await vi.advanceTimersByTimeAsync(waited * 10);
    expect(fetchChanges).toHaveBeenCalledTimes(MAX_DELTA_RETRIES + 1);
    await expect(controller.catchUp()).resolves.toBe('behind');
    expect(fetchChanges).toHaveBeenCalledTimes(MAX_DELTA_RETRIES + 1);
    warn.mockRestore();
    controller.dispose();
  });

  it('will be caught up only through a pass that reads the server after every answer', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    recordCalendarDirectAnswer();
    expect(controller.willBeCaughtUp()).toBe(false);

    // A pass that has yet to read the server will cover the answer.
    const started = Promise.withResolvers<void>();
    const page = Promise.withResolvers<CalendarChangesPage>();
    fetchChanges.mockImplementationOnce(() => {
      started.resolve();
      return page.promise;
    });
    const covering = controller.runDelta();
    expect(controller.willBeCaughtUp()).toBe(true);
    await started.promise;
    expect(controller.willBeCaughtUp()).toBe(true);

    // A later answer it read the server before, until it is asked to run
    // again.
    recordCalendarDirectAnswer();
    expect(controller.willBeCaughtUp()).toBe(false);
    const again = controller.runDelta();
    expect(controller.willBeCaughtUp()).toBe(true);
    page.resolve(changes());
    await Promise.all([covering, again]);
    expect(fetchChanges).toHaveBeenCalledTimes(2);
    expect(controller.caughtUp()).toBe(true);
    controller.dispose();
  });

  it('will not be caught up while a failed delta backs off', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    fetchChanges.mockRejectedValueOnce(new Error('owner handoff'));
    recordCalendarDirectAnswer();
    await expect(controller.runDelta()).rejects.toThrow('owner handoff');

    expect(controller.willBeCaughtUp()).toBe(false);
    vi.setSystemTime(Date.now() + DELTA_RETRY_BASE_MS);
    await expect(controller.catchUp()).resolves.toBe('retried');
    expect(controller.willBeCaughtUp()).toBe(true);
    controller.dispose();
  });

  it('will not be caught up through a pass queued before disposal', async () => {
    const { fetchChanges, controller } = setup([changes()]);
    recordCalendarDirectAnswer();
    const started = Promise.withResolvers<void>();
    const page = Promise.withResolvers<CalendarChangesPage>();
    fetchChanges.mockImplementationOnce(() => {
      started.resolve();
      return page.promise;
    });
    const running = controller.runDelta();
    await started.promise;
    recordCalendarDirectAnswer();
    const queued = controller.runDelta();
    expect(controller.willBeCaughtUp()).toBe(true);

    // Disposed, the controller runs no queued pass.
    controller.dispose();
    expect(controller.willBeCaughtUp()).toBe(false);
    page.resolve(changes());
    await Promise.all([running, queued]);
    expect(fetchChanges).toHaveBeenCalledOnce();
  });

  it('does not count a run cut short by disposal as caught up', async () => {
    const { host, controller } = setup([changes()]);
    const state = Promise.withResolvers<CalendarRangeCacheResult>();
    host.calendarRange.mockImplementationOnce(() => state.promise);
    recordCalendarDirectAnswer();
    const read = controller.catchUp();
    controller.dispose();
    state.resolve(syncState([{ linkId: 'link-1', seq: '1' }]));

    await expect(read).resolves.toBe('behind');
  });
});
