import type { SyncLaneState } from '@graphql-cache/sync-protocol';
import { describe, expect, it } from 'vitest';
import {
  lanesDone,
  type PassLaneInput,
  passLaneRows,
  type SyncLaneRow,
  syncPassStart,
  unlistedSavedLanes,
} from './lane-status';
import {
  reduceSyncDebug,
  type SyncDebugEvent,
  type SyncDebugState,
  syncDebugHistory,
} from './sync-debug';

const iso = (at: number) => new Date(at).toISOString();

/** A lane completed at `completedAt` (ms), its pass started just before. */
function completed(id: string, completedAt: number): SyncLaneState {
  return {
    id,
    resume: null,
    pages: 2,
    items: 40,
    passStartedAt: iso(completedAt - 500),
    completedAt: iso(completedAt),
    watermark: iso(completedAt - 500),
  };
}

/** A lane in the middle of a pass started at `passStartedAt` (ms). */
function resuming(
  id: string,
  pages: number,
  passStartedAt: number,
  before?: SyncLaneState
): SyncLaneState {
  return {
    id,
    resume: { cursor: `c${pages}` },
    pages,
    items: pages * 500,
    passStartedAt: iso(passStartedAt),
    completedAt: before?.completedAt ?? null,
    watermark: before?.watermark ?? null,
  };
}

const statuses = (rows: readonly SyncLaneRow[]) =>
  Object.fromEntries(rows.map((row) => [row.id, row.status]));

function replay(
  events: readonly (readonly [SyncDebugEvent, number])[],
  from?: SyncDebugState
): SyncDebugState | undefined {
  return events.reduce<SyncDebugState | undefined>(
    (state, [event, at]) => reduceSyncDebug(state, event, at),
    from
  );
}

describe('passLaneRows', () => {
  it('lists every lane of the pass in load order before any stream ends', () => {
    const rows = passLaneRows({
      pass: 'first',
      saved: [],
      start: undefined,
      calendar: true,
    });

    expect(rows.map((row) => row.id)).toEqual([
      'channels',
      'task-projects',
      'email-shared',
      'email-recent',
      'calendar-near-*',
      'documents-recent',
      'tasks',
      'tasks-ids',
      'task-projects-ids',
      'channels-ids',
      'documents-ids',
      'crm-companies-ids',
      'crm-contacts-ids',
      'email-shared-ids',
    ]);
    expect(rows.every((row) => row.status === 'not_started')).toBe(true);
    expect(lanesDone(rows)).toEqual({ done: 0, total: 14 });
  });

  it('reads each lane’s status from its saved state and the pass’s start', () => {
    const start = { at: 10_000, session: 3, complete: false };
    const rows = passLaneRows({
      pass: 'second',
      saved: [
        completed('crm-contacts', 12_000),
        // Started this pass, after completing an earlier one.
        resuming('core-rest', 4, 11_000, completed('core-rest', 5_000)),
        completed('documents-rest', 9_000),
        // Exactly at the pass's start counts, as `completedSince` does.
        completed('email-older', 10_000),
      ],
      start,
      calendar: true,
    });

    expect(statuses(rows)).toMatchObject({
      'crm-contacts': 'done',
      'core-rest': 'in_progress',
      'documents-rest': 'done_earlier',
      'email-older': 'done',
      'tasks-details': 'not_started',
    });
    const coreRest = rows.find((row) => row.id === 'core-rest');
    expect(coreRest).toMatchObject({
      pages: 4,
      items: 2_000,
      completedAt: 5_000,
    });
    expect(lanesDone(rows)).toEqual({ done: 2, total: 9 });
  });

  it('shows completed lanes as done earlier while no pass start is known', () => {
    const rows = passLaneRows({
      pass: 'first',
      saved: [completed('tasks', 12_000), resuming('channels', 1, 11_000)],
      start: undefined,
      calendar: undefined,
    });

    expect(statuses(rows)).toMatchObject({
      tasks: 'done_earlier',
      channels: 'in_progress',
    });
  });

  it('groups a pass’s calendar windows into one row that counts them', () => {
    const start = { at: 10_000, session: 1, complete: false };
    const window = (id: string, pages: number, done: boolean) => ({
      id,
      resume: null,
      pages,
      items: pages * 100,
      passStartedAt: iso(11_000),
      completedAt: done ? iso(11_500) : null,
      watermark: done ? iso(11_000) : null,
    });
    const input = (
      saved: SyncLaneState[],
      calendar = true,
      complete = false
    ): PassLaneInput => ({
      pass: 'first',
      saved,
      start: { ...start, complete },
      calendar,
    });

    const running = passLaneRows(
      input([
        window('calendar-near-0', 1, true),
        window('calendar-near-1', 2, true),
        window('calendar-near-2', 1, false),
        // Another pass's group.
        window('calendar-far-0', 3, true),
      ])
    ).find((row) => row.id === 'calendar-near-*');
    expect(running).toMatchObject({
      status: 'in_progress',
      windows: { done: 2, inProgress: 1 },
      pages: 4,
      items: 400,
    });

    // Between windows, or after a stream stopped inside the group, every
    // saved window may be complete with more still to plan: not done yet.
    const between = passLaneRows(
      input([
        window('calendar-near-0', 1, true),
        window('calendar-near-1', 2, true),
      ])
    );
    expect(between.find((row) => row.id === 'calendar-near-*')).toMatchObject({
      status: 'in_progress',
      windows: { done: 2, inProgress: 0 },
    });
    expect(lanesDone(between).done).toBe(0);

    // Once the pass completed, the group is done.
    const done = passLaneRows(
      input(
        [
          window('calendar-near-0', 1, true),
          window('calendar-near-1', 2, true),
        ],
        true,
        true
      )
    );
    expect(done.find((row) => row.id === 'calendar-near-*')).toMatchObject({
      status: 'done',
      windows: { done: 2, inProgress: 0 },
    });
    expect(lanesDone(done).done).toBe(1);

    // A sync without calendars plans no windows: the group does not count.
    const off = passLaneRows(input([], false));
    expect(off.find((row) => row.id === 'calendar-near-*')?.status).toBe('off');
    expect(lanesDone(off).total).toBe(13);
  });

  it('counts a calendar group with no windows left as done once the pass completes', () => {
    const rows = passLaneRows({
      pass: 'second',
      saved: [completed('calendar-far-0', 5_000)],
      start: { at: 10_000, session: 2, complete: true },
      calendar: true,
    });
    expect(rows.find((row) => row.id === 'calendar-far-*')).toMatchObject({
      status: 'done',
      windows: { done: 0, inProgress: 0 },
      completedAt: 5_000,
    });
  });

  it('adds this tab’s failures, skipped lanes and write time to the saved state', () => {
    const state = replay([
      [
        {
          type: 'run',
          run: 1,
          key: 1,
          tab: 't1',
          streamed: true,
          calendar: true,
        },
        1_000,
      ],
      [{ type: 'session', session: 's1' }, 1_000],
      [
        {
          type: 'pass_start',
          session: 's1',
          pass: 'first',
          startedAt: iso(1_000),
        },
        1_000,
      ],
      [
        {
          type: 'stream_end',
          session: 's1',
          pass: 'first',
          index: 0,
          startedAt: 1_000,
          outcome: {
            ok: true,
            result: {
              reason: 'complete',
              durationMs: 900,
              bytes: 4_000,
              lanes: [
                { id: 'tasks', pages: 2, items: 40, writeMs: 30, done: true },
                {
                  id: 'email-shared',
                  pages: 1,
                  items: 10,
                  writeMs: 4,
                  done: false,
                  error: 'timed out',
                },
                {
                  id: 'email-recent',
                  pages: 0,
                  items: 0,
                  writeMs: 0,
                  done: false,
                  error: 'refused',
                },
              ],
            },
          },
        },
        2_000,
      ],
      [
        {
          type: 'lane_failures',
          session: 's1',
          pass: 'first',
          failures: [
            ['email-shared', 3],
            ['email-recent', 1],
          ],
          skipped: ['email-shared'],
        },
        2_000,
      ],
    ]);
    const start = syncPassStart('first', state, []);
    const rows = passLaneRows({
      pass: 'first',
      saved: [
        completed('tasks', 1_900),
        resuming('email-shared', 1, 1_100),
        resuming('email-recent', 3, 1_100),
      ],
      start,
      calendar: true,
    });

    expect(rows.find((row) => row.id === 'tasks')).toMatchObject({
      status: 'done',
      writeMs: 30,
      failures: 0,
    });
    expect(rows.find((row) => row.id === 'email-shared')).toMatchObject({
      status: 'skipped',
      failures: 3,
      error: 'timed out',
    });
    expect(rows.find((row) => row.id === 'email-recent')).toMatchObject({
      status: 'failed',
      pages: 3,
      error: 'refused',
    });
  });

  it('falls back to this tab’s streams when the host cannot report saved state', () => {
    const state = replay([
      [
        {
          type: 'run',
          run: 1,
          key: 1,
          tab: 't1',
          streamed: true,
          calendar: true,
        },
        1_000,
      ],
      [{ type: 'session', session: 's1' }, 1_000],
      [
        {
          type: 'pass_start',
          session: 's1',
          pass: 'first',
          startedAt: iso(1_000),
        },
        1_000,
      ],
      [
        {
          type: 'stream_end',
          session: 's1',
          pass: 'first',
          index: 0,
          startedAt: 1_000,
          outcome: {
            ok: true,
            result: {
              reason: 'deadline',
              durationMs: 900,
              bytes: 4_000,
              lanes: [
                { id: 'channels', pages: 1, items: 9, writeMs: 3, done: true },
                { id: 'tasks', pages: 2, items: 40, writeMs: 5, done: false },
                {
                  id: 'calendar-near-0',
                  pages: 1,
                  items: 7,
                  writeMs: 2,
                  done: true,
                },
                {
                  id: 'lane-from-later',
                  pages: 1,
                  items: 1,
                  writeMs: 1,
                  done: true,
                },
              ],
            },
          },
        },
        2_000,
      ],
    ]);
    const rows = passLaneRows({
      pass: 'first',
      saved: undefined,
      start: syncPassStart('first', state, []),
      calendar: true,
    });

    expect(statuses(rows)).toMatchObject({
      channels: 'done',
      tasks: 'in_progress',
      'task-projects': 'not_started',
      'calendar-near-*': 'in_progress',
      // A lane the order does not list still shows, after the listed ones.
      'lane-from-later': 'done',
    });
    expect(rows.at(-1)?.id).toBe('lane-from-later');
  });
});

describe('syncPassStart', () => {
  // The page reloaded while S1's first pass ran: its own sync (S2) has begun
  // but not started a pass yet, then starts the first pass again.
  it('measures a reloaded page from the stored session until its own pass starts', () => {
    const before = replay([
      [
        {
          type: 'run',
          run: 1,
          key: 1,
          tab: 't1',
          streamed: true,
          calendar: true,
        },
        1_000,
      ],
      [{ type: 'session', session: 's1' }, 1_000],
      [
        {
          type: 'pass_start',
          session: 's1',
          pass: 'first',
          startedAt: iso(1_000),
        },
        1_000,
      ],
    ]);
    if (!before) throw new Error('no state');
    const history = syncDebugHistory(before);

    const reloaded = replay([
      [
        {
          type: 'run',
          run: 2,
          key: 1,
          tab: 't2',
          streamed: true,
          calendar: true,
          history,
        },
        5_000,
      ],
    ]);
    const saved = [
      completed('channels', 2_000),
      completed('tasks', 3_000),
      resuming('task-projects', 2, 3_500),
    ];
    const reloadedStart = syncPassStart(
      'first',
      reloaded,
      reloaded?.earlier ?? []
    );
    expect(reloadedStart).toEqual({ at: 1_000, session: 1, complete: false });
    expect(
      statuses(
        passLaneRows({
          pass: 'first',
          saved,
          start: reloadedStart,
          calendar: true,
        })
      )
    ).toMatchObject({
      channels: 'done',
      tasks: 'done',
      'task-projects': 'in_progress',
    });
    // No session began the second pass.
    expect(
      syncPassStart('second', reloaded, reloaded?.earlier ?? [])
    ).toBeUndefined();

    // S2 begins the first pass again: what S1 did is from before it.
    const restarted = replay(
      [
        [{ type: 'session', session: 's2' }, 5_000],
        [
          {
            type: 'pass_start',
            session: 's2',
            pass: 'first',
            startedAt: iso(5_000),
          },
          5_000,
        ],
      ],
      reloaded
    );
    const restartedStart = syncPassStart(
      'first',
      restarted,
      restarted?.earlier ?? []
    );
    expect(restartedStart).toMatchObject({ at: 5_000, session: 2 });
    expect(
      statuses(
        passLaneRows({
          pass: 'first',
          saved,
          start: restartedStart,
          calendar: true,
        })
      )
    ).toMatchObject({
      channels: 'done_earlier',
      tasks: 'done_earlier',
      'task-projects': 'in_progress',
    });
  });

  it('takes the latest stored session that began the pass in another tab', () => {
    const start = syncPassStart('second', undefined, [
      {
        number: 4,
        tab: 't1',
        startedAt: 1_000,
        mode: 'streamed',
        calendar: true,
        passes: {
          first: {
            startedAt: 1_000,
            ended: { at: 2_000, outcome: 'complete' },
          },
          second: {
            startedAt: 2_100,
            ended: { at: 9_000, outcome: 'complete' },
          },
        },
      },
      {
        number: 5,
        tab: 't2',
        startedAt: 10_000,
        mode: 'streamed',
        calendar: true,
        passes: { first: { startedAt: 10_000 } },
      },
    ]);
    expect(start).toEqual({ at: 2_100, session: 4, complete: true });
  });
});

describe('unlistedSavedLanes', () => {
  it('keeps the saved lanes no pass lists', () => {
    expect(
      unlistedSavedLanes([
        completed('tasks', 1_000),
        completed('calendar-far-3', 1_000),
        completed('retired-lane', 1_000),
      ]).map((lane) => lane.id)
    ).toEqual(['retired-lane']);
  });
});
