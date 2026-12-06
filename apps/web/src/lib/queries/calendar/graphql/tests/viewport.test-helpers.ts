import type { CalendarRangeCacheResult } from '@graphql-cache/index';
import { OWNER_HANDOFF_BLOCKED_ERROR_CODE } from '@graphql-cache/protocol';
import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import { vi } from 'vitest';
import { createCalendarOccurrenceQueryRange } from '../../occurrences';
import type { CalendarOccurrencePage } from '../range';
import { markCalendarCacheAnswered } from '../readiness';
import { readCalendarViewport } from '../viewport';
import { graphqlOccurrence } from './fixtures';

// Weeks, answers and hosts the viewport read tests share. Each test file
// keeps its own module mocks and fake-timer hooks.

export const DAY_MS = 86_400_000;
export const week = createCalendarOccurrenceQueryRange(
  new Date(2026, 9, 5),
  new Date(2026, 9, 12)
);
export const KEY = 'GraphqlCalendarOccurrence:event-1:a';
export const serverData = { items: [], syncStatus: CalendarSyncStatus.ready };

export const covered = (
  overrides: Partial<Extract<CalendarRangeCacheResult, { kind: 'range' }>> = {}
): CalendarRangeCacheResult => ({
  kind: 'range',
  revision: '1' as never,
  occurrenceKeys: [KEY],
  gaps: [],
  freshness: 'fresh',
  uncertainEventKeys: [],
  optimistic: false,
  watermark: null,
  ...overrides,
});

export const page = (): CalendarOccurrencePage => ({
  nodes: [],
  hasNextPage: false,
  endCursor: null,
  syncStatus: 'READY',
  watermark: [{ linkId: 'link-1', seq: '9' }],
});

export const never = <T>() => new Promise<T>(() => {});

export function handoffBlocked() {
  return Object.assign(
    new Error('cache reads unavailable after owner handoff timeout'),
    { errorCode: OWNER_HANDOFF_BLOCKED_ERROR_CODE }
  );
}

export function answeredHost() {
  const host = {
    calendarRange: vi.fn(async () => covered()),
    calendarCommit: vi.fn(async () => ({
      kind: 'committed' as const,
      revision: '2' as never,
      changed: [],
    })),
    readRecordsByKeys: vi.fn(async ({ keys }: { keys: string[] }) => ({
      revision: '2' as never,
      records: keys.map((recordKey) => ({
        recordKey,
        record: graphqlOccurrence({
          id: recordKey.slice('GraphqlCalendarOccurrence:'.length),
        }),
      })),
    })),
  };
  markCalendarCacheAnswered(host);
  return host;
}

export function fakeSpan() {
  const attributes: Record<string, unknown> = {};
  const events: string[] = [];
  return {
    attributes,
    events,
    setAttr: (name: string, value: unknown) => {
      attributes[name] = value;
    },
    event: (name: string) => {
      events.push(name);
    },
  };
}

export function read(
  host: ReturnType<typeof answeredHost>,
  options: Partial<Parameters<typeof readCalendarViewport>[2]> = {}
) {
  const span = fakeSpan();
  const direct = options.direct ?? vi.fn(async () => serverData);
  const result = readCalendarViewport(host, week, {
    direct,
    span,
    ...options,
  });
  return { result, span, direct };
}

export function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((ok) => {
    resolve = ok;
  });
  return { promise, resolve };
}

/** Whether `result` has settled, and how. */
export function settlement<T>(result: Promise<T>) {
  const state: { outcome?: PromiseSettledResult<T> } = {};
  const watch = async () => {
    [state.outcome] = await Promise.allSettled([result]);
  };
  return { state, settled: watch() };
}

export function visibility() {
  const state = vi
    .spyOn(document, 'visibilityState', 'get')
    .mockReturnValue('visible');
  return (next: DocumentVisibilityState) => {
    state.mockReturnValue(next);
    document.dispatchEvent(new Event('visibilitychange'));
  };
}
