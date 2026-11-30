import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  clearSyncDebug,
  recordSyncDebug,
  recordSyncDebugRun,
  reduceSyncDebug,
  SYNC_DEBUG_SESSIONS,
  SYNC_DEBUG_STREAMS,
  type SyncDebugEvent,
  type SyncDebugState,
  syncDebug,
} from './sync-debug';
import { readSyncDebugHistory } from './sync-debug-history';

/** The state after `events`, each at its time. */
function replay(
  events: readonly (readonly [SyncDebugEvent, number])[],
  from?: SyncDebugState
): SyncDebugState | undefined {
  return events.reduce<SyncDebugState | undefined>(
    (state, [event, at]) => reduceSyncDebug(state, event, at),
    from
  );
}

const iso = (at: number) => new Date(at).toISOString();

const started: (readonly [SyncDebugEvent, number])[] = [
  [{ type: 'run', run: 1, streamed: true, calendar: true }, 1_000],
  [{ type: 'session', session: 's1' }, 1_000],
  [
    { type: 'pass_start', session: 's1', pass: 'first', startedAt: iso(900) },
    1_000,
  ],
];

describe('reduceSyncDebug', () => {
  it('tracks each lane across a pass’s streams', () => {
    const state = replay([
      ...started,
      [{ type: 'stream_start', session: 's1', pass: 'first', index: 0 }, 1_000],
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
                { id: 'tasks', pages: 2, items: 200, writeMs: 30, done: true },
                {
                  id: 'documents-recent',
                  pages: 1,
                  items: 100,
                  writeMs: 10,
                  done: false,
                },
              ],
            },
          },
        },
        2_000,
      ],
      [{ type: 'stream_start', session: 's1', pass: 'first', index: 1 }, 2_000],
      [
        {
          type: 'stream_end',
          session: 's1',
          pass: 'first',
          index: 1,
          startedAt: 2_000,
          outcome: {
            ok: false,
            failure: { kind: 'stream', message: 'reset', class: 'network' },
            partial: {
              reason: 'deadline',
              durationMs: 400,
              bytes: 1_000,
              lanes: [
                {
                  id: 'documents-recent',
                  pages: 1,
                  items: 100,
                  writeMs: 5,
                  done: false,
                  error: 'page refused',
                },
              ],
            },
          },
        },
        3_000,
      ],
    ]);

    const pass = state?.passes.first;
    expect(pass?.streams).toBe(2);
    // The pass's own start, which its streams send as `completedSince`.
    expect(pass?.startedAt).toBe(900);
    expect(pass?.lanes).toEqual([
      {
        id: 'tasks',
        status: 'done',
        pages: 2,
        items: 200,
        writeMs: 30,
        failures: 0,
      },
      {
        id: 'documents-recent',
        status: 'failed',
        pages: 2,
        items: 200,
        writeMs: 15,
        failures: 0,
        error: 'page refused',
      },
    ]);
    expect(state?.activity).toBeUndefined();
    expect(state?.streams.map((stream) => stream.outcome)).toEqual([
      'deadline',
      'stream',
    ]);
    expect(state?.streams[1]).toMatchObject({
      failureClass: 'network',
      durationMs: 400,
      written: { bytes: 1_000, pages: 1, items: 100, lanes: 1 },
      failedLanes: 1,
    });
  });

  it('marks a lane skipped once the run loop leaves it out', () => {
    const state = replay([
      ...started,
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
                { id: 'tasks', pages: 2, items: 200, writeMs: 30, done: true },
                {
                  id: 'email-shared',
                  pages: 0,
                  items: 0,
                  writeMs: 0,
                  done: false,
                  error: 'timed out',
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
          failures: [['email-shared', 3]],
          skipped: ['email-shared'],
        },
        2_000,
      ],
    ]);

    expect(
      state?.passes.first?.lanes.map((lane) => [
        lane.id,
        lane.status,
        lane.failures,
      ])
    ).toEqual([
      ['tasks', 'done', 0],
      ['email-shared', 'skipped', 3],
    ]);
  });

  it('completes a pass, and reports all synced once the second pass completes', () => {
    const firstDone = replay([
      ...started,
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
              reason: 'maxPages',
              durationMs: 900,
              bytes: 4_000,
              lanes: [
                {
                  id: 'channels',
                  pages: 1,
                  items: 50,
                  writeMs: 5,
                  done: false,
                },
              ],
            },
          },
        },
        2_000,
      ],
      // The stream that finished `channels` failed without a result; the
      // next one leaves the lane out as done since the pass began.
      [
        {
          type: 'stream_end',
          session: 's1',
          pass: 'first',
          index: 1,
          startedAt: 2_000,
          outcome: {
            ok: true,
            result: {
              reason: 'complete',
              durationMs: 10,
              bytes: 10,
              lanes: [],
            },
          },
        },
        3_000,
      ],
      [
        { type: 'pass_end', session: 's1', pass: 'first', outcome: 'complete' },
        3_000,
      ],
    ]);

    expect(firstDone?.passes.first?.ended).toEqual({
      at: 3_000,
      outcome: 'complete',
    });
    expect(firstDone?.passes.first?.lanes[0]?.status).toBe('done');
    expect(firstDone?.syncedAt).toBeUndefined();

    const allSynced = replay(
      [
        [
          {
            type: 'pass_start',
            session: 's1',
            pass: 'second',
            startedAt: iso(3_900),
          },
          4_000,
        ],
        [
          {
            type: 'pass_end',
            session: 's1',
            pass: 'second',
            outcome: 'complete',
          },
          9_000,
        ],
      ],
      firstDone
    );

    expect(allSynced?.passes.second?.startedAt).toBe(3_900);
    expect(allSynced?.syncedAt).toBe(9_000);
  });

  it('keeps a stopped pass’s lanes when a resumed sync runs it again', () => {
    const state = replay([
      ...started,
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
                { id: 'tasks', pages: 2, items: 200, writeMs: 30, done: true },
              ],
            },
          },
        },
        2_000,
      ],
      [
        { type: 'pass_end', session: 's1', pass: 'first', outcome: 'http' },
        3_000,
      ],
      [{ type: 'wait', session: 's1', wait: 'resume', ms: 60_000 }, 3_000],
      [{ type: 'resumed', session: 's1', by: 'online' }, 10_000],
      [
        {
          type: 'pass_start',
          session: 's1',
          pass: 'first',
          startedAt: iso(900),
        },
        10_000,
      ],
    ]);

    expect(state?.passes.first?.ended).toBeUndefined();
    expect(state?.passes.first?.startedAt).toBe(900);
    expect(state?.passes.first?.lanes.map((lane) => lane.id)).toEqual([
      'tasks',
    ]);
    expect(state?.resumes).toBe(1);
    expect(state?.resumedBy).toBe('online');
    expect(state?.activity).toBeUndefined();
  });

  it('shows the current stream and the wait that follows it', () => {
    const streaming = replay([
      ...started,
      [{ type: 'stream_start', session: 's1', pass: 'first', index: 4 }, 5_000],
    ]);
    expect(streaming?.activity).toEqual({
      kind: 'stream',
      pass: 'first',
      index: 4,
      since: 5_000,
    });

    const waiting = replay(
      [
        [
          {
            type: 'wait',
            session: 's1',
            wait: 'busy',
            ms: 30_000,
            status: 503,
          },
          6_000,
        ],
      ],
      streaming
    );
    expect(waiting?.activity).toEqual({
      kind: 'wait',
      wait: 'busy',
      since: 6_000,
      until: 36_000,
      status: 503,
    });
  });

  it('records a fallback to paging and when the paged backfill finished', () => {
    const state = replay([
      ...started,
      [
        { type: 'pass_end', session: 's1', pass: 'first', outcome: 'fallback' },
        2_000,
      ],
      [
        {
          type: 'paged_start',
          run: 1,
          reason: { fallback: 'server_refused', status: 403 },
        },
        2_000,
      ],
      [{ type: 'paged_end', run: 1, outcome: 'complete' }, 8_000],
    ]);

    expect(state?.mode).toBe('paged');
    expect(state?.pagedReason).toEqual({
      fallback: 'server_refused',
      status: 403,
    });
    expect(state?.paged).toEqual({
      startedAt: 2_000,
      ended: { at: 8_000, outcome: 'complete' },
    });
    expect(state?.syncedAt).toBe(8_000);
  });

  it('starts over on a new run and drops what the previous run settles later', () => {
    const state = replay([
      ...started,
      [{ type: 'stream_start', session: 's1', pass: 'first', index: 0 }, 1_000],
      [{ type: 'interrupted', run: 1 }, 2_000],
      [{ type: 'run', run: 2, streamed: false, calendar: false }, 2_500],
      [
        {
          type: 'stream_end',
          session: 's1',
          pass: 'first',
          index: 0,
          startedAt: 1_000,
          outcome: { ok: false, failure: { kind: 'aborted' } },
          stop: 'interrupt',
        },
        2_600,
      ],
      [{ type: 'interrupted', run: 1 }, 2_700],
      [
        { type: 'paged_start', run: 2, reason: { fallback: 'flag_off' } },
        3_000,
      ],
    ]);

    expect(state).toEqual({
      run: 2,
      startedAt: 2_500,
      streamedFlag: false,
      calendar: false,
      mode: 'paged',
      pagedReason: { fallback: 'flag_off' },
      resumes: 0,
      passes: {},
      streams: [],
      earlier: [],
      paged: { startedAt: 3_000 },
      activity: undefined,
    });
  });

  it('records nothing before a run starts', () => {
    expect(
      reduceSyncDebug(undefined, { type: 'session', session: 's1' }, 1_000)
    ).toBeUndefined();
  });

  it(`keeps the last ${SYNC_DEBUG_STREAMS} streams`, () => {
    const ends = Array.from(
      { length: 60 },
      (_, index): readonly [SyncDebugEvent, number] => [
        {
          type: 'stream_end',
          session: 's1',
          pass: 'first',
          index,
          startedAt: 1_000,
          outcome: { ok: false, failure: { kind: 'stalled' } },
        },
        2_000 + index,
      ]
    );
    const state = replay([...started, ...ends]);

    expect(state?.streams).toHaveLength(50);
    expect(state?.streams[0]?.index).toBe(10);
    expect(state?.streams[49]?.index).toBe(59);
    expect(state?.streams[0]?.durationMs).toBe(1_010);
  });
});

describe('stored history', () => {
  beforeEach(() => {
    localStorage.clear();
    clearSyncDebug();
  });

  const streamEnd = (session: string, index: number): SyncDebugEvent => ({
    type: 'stream_end',
    session,
    pass: 'first',
    index,
    startedAt: 1_000,
    outcome: { ok: false, failure: { kind: 'stalled' } },
  });

  it('survives a reload, numbering sessions on and keeping the last streams', async () => {
    const run = recordSyncDebugRun('user-1', true, true);
    recordSyncDebug({ type: 'session', session: 's1' });
    recordSyncDebug({
      type: 'pass_start',
      session: 's1',
      pass: 'first',
      startedAt: iso(1_000),
    });
    for (let index = 0; index < 60; index += 1)
      recordSyncDebug(streamEnd('s1', index));
    recordSyncDebug({ type: 'interrupted', run });

    const stored = readSyncDebugHistory('user-1');
    expect(stored?.streams).toHaveLength(SYNC_DEBUG_STREAMS);
    expect(stored?.streams[0]).toMatchObject({ session: 1, index: 10 });
    expect(stored?.sessions).toEqual([
      {
        number: 1,
        startedAt: expect.any(Number),
        mode: 'streamed',
        calendar: true,
        session: 's1',
        passes: { first: { startedAt: 1_000 } },
        interruptedAt: expect.any(Number),
      },
    ]);

    // A reloaded page starts with nothing in memory.
    vi.resetModules();
    const reloaded = await import('./sync-debug');
    expect(reloaded.syncDebug()).toBeUndefined();
    expect(reloaded.recordSyncDebugRun('user-1', true, true)).toBe(2);
    expect(reloaded.syncDebug()?.earlier.map((s) => s.number)).toEqual([1]);
    expect(reloaded.syncDebug()?.streams).toHaveLength(SYNC_DEBUG_STREAMS);

    reloaded.recordSyncDebug({ type: 'session', session: 's2' });
    reloaded.recordSyncDebug(streamEnd('s2', 0));
    const streams = reloaded.syncDebug()?.streams ?? [];
    expect(streams.at(-1)).toMatchObject({ session: 2, index: 0 });
    expect(streams[0]).toMatchObject({ session: 1, index: 11 });
    expect(
      readSyncDebugHistory('user-1')?.sessions.map((s) => s.number)
    ).toEqual([1, 2]);
  });

  it(`keeps the last ${SYNC_DEBUG_SESSIONS} sessions`, () => {
    for (let index = 0; index < 25; index += 1)
      recordSyncDebugRun('user-1', false, false);

    expect(
      readSyncDebugHistory('user-1')?.sessions.map((s) => s.number)
    ).toEqual(Array.from({ length: 20 }, (_, index) => index + 6));
  });

  it('keeps one user’s history, and none after sign-out', () => {
    recordSyncDebugRun('user-1', true, true);
    expect(readSyncDebugHistory('user-2')).toBeUndefined();

    expect(recordSyncDebugRun('user-2', true, true)).toBe(1);
    expect(syncDebug()?.earlier).toEqual([]);
    expect(readSyncDebugHistory('user-1')).toBeUndefined();

    clearSyncDebug();
    expect(syncDebug()).toBeUndefined();
    expect(readSyncDebugHistory('user-2')).toBeUndefined();
    // What the stopping sync records afterwards is dropped, not stored.
    recordSyncDebug({ type: 'interrupted', run: 1 });
    expect(syncDebug()).toBeUndefined();
    expect(readSyncDebugHistory('user-2')).toBeUndefined();
  });

  it('records without browser storage', () => {
    const fail = () => {
      throw new Error('storage unavailable');
    };
    const getItem = vi.spyOn(Storage.prototype, 'getItem');
    const setItem = vi.spyOn(Storage.prototype, 'setItem');
    getItem.mockImplementation(fail);
    setItem.mockImplementation(fail);
    try {
      expect(recordSyncDebugRun('user-1', true, true)).toBe(1);
      recordSyncDebug({ type: 'session', session: 's1' });
      recordSyncDebug(streamEnd('s1', 0));
      expect(syncDebug()?.streams).toHaveLength(1);
      // The next session in this page is still numbered on.
      expect(recordSyncDebugRun('user-1', true, true)).toBe(2);
    } finally {
      getItem.mockRestore();
      setItem.mockRestore();
    }
  });

  it('ignores a stored history it cannot read', () => {
    localStorage.setItem(
      'macro:cache-sync-debug',
      JSON.stringify({
        version: 1,
        user: 'user-1',
        sessions: [{ number: 'one' }],
        streams: [],
      })
    );
    expect(readSyncDebugHistory('user-1')).toBeUndefined();
    expect(recordSyncDebugRun('user-1', true, true)).toBe(1);
  });
});
