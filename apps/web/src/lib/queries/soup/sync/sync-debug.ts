/**
 * What the leader tab's cache sync has done so far, for the staff-only view
 * in Settings → Debug (`features/settings/components/cache-sync-debug.tsx`).
 *
 * The run loop (`stream.ts`) and `runCacheSync` (`backfill.ts`) record small
 * events; `reduceSyncDebug` folds them into one state the view reads. The
 * host reports a stream's lanes only when the stream ends, so these lanes
 * move per stream; the view reads each lane's saved state from the cache for
 * the rest (`lane-status.ts`). Recording never throws into the sync, and with
 * no view open it only folds the event: the signal has no readers.
 *
 * Each run is a session, numbered per user across reloads. Its summary and
 * the last `SYNC_DEBUG_STREAMS` streams are kept in browser storage
 * (`sync-debug-history.ts`), so a reloaded page and the tabs that do not
 * lead show what earlier sessions did. Only the latest stored session's tab
 * writes there, and nothing is recorded without a signed-in session.
 *
 * The state lives at module level, not in a context, because the sync runs
 * in fibers outside any component tree, and only the tab that leads the sync
 * records anything: in another tab the state stays empty.
 */

import { hasLoginCookie } from '@core/util/cookies';
import type {
  SyncFailure,
  SyncPass,
  SyncRunOutcome,
} from '@graphql-cache/sync-protocol';
import { createSignal, untrack } from 'solid-js';
import type { PagedSyncReason } from './policy';
import type { SyncResumeReason } from './resume';
import {
  readSyncDebugHistory,
  removeSyncDebugHistory,
  writeSyncDebugHistory,
} from './sync-debug-history';
import type { SyncPassOutcome, SyncStop } from './telemetry';

/** Ended streams the view keeps, oldest dropped first. */
export const SYNC_DEBUG_STREAMS = 50;

/** Sessions whose summary the view keeps, oldest dropped first. */
export const SYNC_DEBUG_SESSIONS = 20;

/** Characters of a lane's error the view keeps. */
const LANE_ERROR_CHARS = 200;

/**
 * Where a lane stands in its pass: `pending` until a stream reports it done
 * (`done`) or failed (`failed`, retried later in the pass); `skipped` once it
 * failed often enough that the pass leaves it out (it resumes next sync).
 */
export type SyncDebugLaneStatus = 'pending' | 'done' | 'failed' | 'skipped';

export type SyncDebugLane = {
  id: string;
  status: SyncDebugLaneStatus;
  /** Totals over the pass's streams, failed streams' partial results
   * included. */
  pages: number;
  items: number;
  writeMs: number;
  /** The run loop's count of this lane's failures in the pass. */
  failures: number;
  /** The last failure's message, cut to `LANE_ERROR_CHARS`. */
  error?: string;
};

export type SyncDebugPassEnd = { at: number; outcome: SyncPassOutcome };

export type SyncDebugPass = {
  pass: SyncPass;
  /**
   * The pass's start (its streams' `completedSince`), on the clock the cache
   * stamps a lane's `completedAt` with: a lane completed since is done in
   * this pass. A resumed sync keeps it.
   */
  startedAt: number;
  /** Set when the pass ended; cleared when a resumed sync runs it again. */
  ended?: SyncDebugPassEnd;
  streams: number;
  /** The lanes its streams reported, in the order they first did. */
  lanes: SyncDebugLane[];
};

/** One ended stream, as the history lists it. */
export type SyncDebugStream = {
  /** The session (`SyncDebugState.run`) that ran it. */
  session: number;
  pass: SyncPass;
  index: number;
  endedAt: number;
  /** The host's duration when it reported a result, else the time from
   * start to end. */
  durationMs: number;
  /** `complete`, `maxPages`, `deadline`, or the failure kind. */
  outcome: SyncRunResultReason | SyncFailure['kind'];
  stop?: SyncStop;
  /** The HTTP status of an `http` failure. */
  status?: number;
  /** The class of a `stream` failure. */
  failureClass?: string;
  /** What it wrote: its result, or a failed stream's partial one. */
  written?: { bytes: number; pages: number; items: number; lanes: number };
  failedLanes: number;
};

type SyncRunResultReason = 'complete' | 'maxPages' | 'deadline';

/** What the sync waits on between streams. */
export type SyncDebugWait =
  /** The server answered busy; waiting out its `Retry-After`. */
  | 'busy'
  /** A stream failed; backing off before the retry. */
  | 'retry'
  /** A lane failed; pausing before the stream that re-runs it. */
  | 'lane_retry'
  /** The pause between second-pass streams. */
  | 'pause'
  /** Stopped after its retries; waiting for online, foreground or a timer. */
  | 'resume';

export type SyncDebugActivity =
  | { kind: 'stream'; pass: SyncPass; index: number; since: number }
  | {
      kind: 'wait';
      wait: SyncDebugWait;
      since: number;
      /** When the wait's pause runs out (a resume may come sooner). */
      until?: number;
      /** The busy answer's HTTP status. */
      status?: number;
    };

/** What the view shows of a session once it is over, or in another tab. */
export type SyncDebugSessionSummary = {
  number: number;
  /** The tab that ran it (`SYNC_DEBUG_TAB` there). */
  tab: string;
  startedAt: number;
  mode: 'streamed' | 'paged';
  calendar: boolean;
  pagedReason?: PagedSyncReason;
  /** `cache.sync_session` of its streamed sync. */
  session?: string;
  passes: Partial<
    Record<SyncPass, { startedAt: number; ended?: SyncDebugPassEnd }>
  >;
  syncedAt?: number;
  interruptedAt?: number;
};

/** What browser storage keeps for the view: recent sessions and streams,
 * oldest first. */
export type SyncDebugHistory = {
  sessions: SyncDebugSessionSummary[];
  streams: SyncDebugStream[];
};

export type SyncDebugState = {
  /**
   * The session's number: each run of the sync is one, counted per user
   * across reloads. Events from an earlier session are dropped.
   */
  run: number;
  /**
   * The run's key within the tab that runs it, never reused there: events
   * of an earlier run (another user's, too) are dropped.
   */
  key: number;
  /** The tab that runs it. */
  tab: string;
  startedAt: number;
  /** Whether this run was asked to stream (the streamed sync flag). */
  streamedFlag: boolean;
  calendar: boolean;
  mode: 'streamed' | 'paged';
  /** Why it pages, once it does. */
  pagedReason?: PagedSyncReason;
  /** `cache.sync_session` of the streamed sync. */
  session?: string;
  /** Resumes after stops so far, and what woke the last one. */
  resumes: number;
  resumedBy?: SyncResumeReason;
  passes: { first?: SyncDebugPass; second?: SyncDebugPass };
  activity?: SyncDebugActivity;
  /** The last `SYNC_DEBUG_STREAMS` ended streams, oldest first, earlier
   * sessions' included. */
  streams: SyncDebugStream[];
  /** Earlier sessions, oldest first. */
  earlier: SyncDebugSessionSummary[];
  /** The paged backfill's run, when it runs. */
  paged?: {
    startedAt: number;
    ended?: { at: number; outcome: SyncDebugRunOutcome };
  };
  /** Both passes completed, or the paged backfill did. */
  syncedAt?: number;
  /** The app stopped this run (a restart, or another tab took the lead). */
  interruptedAt?: number;
};

export type SyncDebugRunOutcome = 'complete' | 'interrupted' | 'failed';

/** An event of the current streamed sync, named by its session. */
type SessionEvent =
  /** `startedAt`: the pass's start as an ISO time, its `completedSince`. */
  | { type: 'pass_start'; pass: SyncPass; startedAt: string }
  | { type: 'stream_start'; pass: SyncPass; index: number }
  | {
      type: 'stream_end';
      pass: SyncPass;
      index: number;
      startedAt: number;
      outcome: SyncRunOutcome;
      stop?: SyncStop;
    }
  | {
      type: 'lane_failures';
      pass: SyncPass;
      /** The run loop's failure count per lane in the pass. */
      failures: readonly (readonly [string, number])[];
      /** Lanes the pass now leaves out. */
      skipped: readonly string[];
    }
  | { type: 'wait'; wait: SyncDebugWait; ms?: number; status?: number }
  | { type: 'resumed'; by: SyncResumeReason }
  | { type: 'pass_end'; pass: SyncPass; outcome: SyncPassOutcome };

/** An event of the current run, named by its key. */
type RunEvent =
  | { type: 'paged_start'; reason: PagedSyncReason }
  | { type: 'paged_end'; outcome: SyncDebugRunOutcome }
  | { type: 'interrupted' };

export type SyncDebugEvent =
  | {
      type: 'run';
      /** The session's number. */
      run: number;
      key: number;
      tab: string;
      streamed: boolean;
      calendar: boolean;
      /** What earlier sessions left in browser storage. */
      history?: SyncDebugHistory;
    }
  | { type: 'session'; session: string }
  | (SessionEvent & { session: string })
  | (RunEvent & { key: number });

const sumLanes = (
  outcome: SyncRunOutcome,
  key: 'pages' | 'items' | 'writeMs'
): number => {
  const written = outcome.ok ? outcome.result : outcome.partial;
  return written?.lanes.reduce((sum, lane) => sum + lane[key], 0) ?? 0;
};

/** The history entry for a stream that ended with `outcome`. */
function endedStream(
  session: number,
  event: Extract<SessionEvent, { type: 'stream_end' }>,
  at: number
): SyncDebugStream {
  const { outcome } = event;
  const written = outcome.ok ? outcome.result : outcome.partial;
  const stream: SyncDebugStream = {
    session,
    pass: event.pass,
    index: event.index,
    endedAt: at,
    durationMs: written?.durationMs ?? at - event.startedAt,
    outcome: outcome.ok ? outcome.result.reason : outcome.failure.kind,
    failedLanes:
      written?.lanes.filter((lane) => lane.error !== undefined).length ?? 0,
  };
  if (event.stop) stream.stop = event.stop;
  if (written) {
    stream.written = {
      bytes: written.bytes,
      pages: sumLanes(outcome, 'pages'),
      items: sumLanes(outcome, 'items'),
      lanes: written.lanes.length,
    };
  }
  if (!outcome.ok) {
    const { failure } = outcome;
    if (failure.kind === 'http') stream.status = failure.status;
    if (failure.kind === 'stream' && failure.class)
      stream.failureClass = failure.class;
  }
  return stream;
}

/**
 * `pass` with what a stream wrote: each lane it reported adds its pages,
 * items and write time, and takes the status the stream left it in. A lane
 * reported again after it was done (a `refetch` rerun) is pending again.
 */
function withStreamLanes(
  pass: SyncDebugPass,
  outcome: SyncRunOutcome
): SyncDebugPass {
  const written = outcome.ok ? outcome.result : outcome.partial;
  const lanes = [...pass.lanes];
  for (const reported of written?.lanes ?? []) {
    const index = lanes.findIndex((lane) => lane.id === reported.id);
    const before: SyncDebugLane = lanes[index] ?? {
      id: reported.id,
      status: 'pending',
      pages: 0,
      items: 0,
      writeMs: 0,
      failures: 0,
    };
    const lane: SyncDebugLane = {
      ...before,
      pages: before.pages + reported.pages,
      items: before.items + reported.items,
      writeMs: before.writeMs + reported.writeMs,
      status: 'pending',
    };
    if (reported.done) {
      lane.status = 'done';
    } else if (reported.error !== undefined) {
      lane.status = 'failed';
      lane.error = reported.error.slice(0, LANE_ERROR_CHARS);
    }
    if (index === -1) lanes.push(lane);
    else lanes[index] = lane;
  }
  return { ...pass, lanes };
}

/** `pass` with the run loop's lane failure counts and skipped lanes. */
function withLaneFailures(
  pass: SyncDebugPass,
  event: Extract<SessionEvent, { type: 'lane_failures' }>
): SyncDebugPass {
  const failures = new Map(event.failures);
  const lanes = pass.lanes.map((lane): SyncDebugLane => {
    const count = failures.get(lane.id) ?? lane.failures;
    const skipped = event.skipped.includes(lane.id) && lane.status !== 'done';
    return {
      ...lane,
      failures: count,
      status: skipped ? 'skipped' : lane.status,
    };
  });
  return { ...pass, lanes };
}

/**
 * `pass` once it completed. The pass completes on a `complete` stream that
 * left no lane to retry, and a stream leaves out a lane done since the pass
 * began, so a lane still pending then was done by a stream whose result was
 * lost (a failed stream that reported nothing). Skipped lanes stay skipped.
 */
function completedPass(pass: SyncDebugPass): SyncDebugPass {
  const lanes = pass.lanes.map(
    (lane): SyncDebugLane =>
      lane.status === 'pending' ? { ...lane, status: 'done' } : lane
  );
  return { ...pass, lanes };
}

function sessionEvent(
  state: SyncDebugState,
  event: SessionEvent,
  at: number
): SyncDebugState {
  switch (event.type) {
    case 'pass_start': {
      const before = state.passes[event.pass];
      const startedAt = Date.parse(event.startedAt);
      const pass: SyncDebugPass = before
        ? { ...before, ended: undefined }
        : {
            pass: event.pass,
            startedAt: Number.isNaN(startedAt) ? at : startedAt,
            streams: 0,
            lanes: [],
          };
      return { ...state, passes: { ...state.passes, [event.pass]: pass } };
    }

    case 'stream_start': {
      const pass = state.passes[event.pass];
      const activity: SyncDebugActivity = {
        kind: 'stream',
        pass: event.pass,
        index: event.index,
        since: at,
      };
      if (!pass) return { ...state, activity };
      const counted = { ...pass, streams: pass.streams + 1 };
      return {
        ...state,
        activity,
        passes: { ...state.passes, [event.pass]: counted },
      };
    }

    case 'stream_end': {
      const pass = state.passes[event.pass];
      const streams = [
        ...state.streams,
        endedStream(state.run, event, at),
      ].slice(-SYNC_DEBUG_STREAMS);
      const passes = pass
        ? {
            ...state.passes,
            [event.pass]: withStreamLanes(pass, event.outcome),
          }
        : state.passes;
      return { ...state, activity: undefined, streams, passes };
    }

    case 'lane_failures': {
      const pass = state.passes[event.pass];
      if (!pass) return state;
      return {
        ...state,
        passes: {
          ...state.passes,
          [event.pass]: withLaneFailures(pass, event),
        },
      };
    }

    case 'wait': {
      const activity: SyncDebugActivity = {
        kind: 'wait',
        wait: event.wait,
        since: at,
      };
      if (event.ms !== undefined) activity.until = at + event.ms;
      if (event.status !== undefined) activity.status = event.status;
      return { ...state, activity };
    }

    case 'resumed':
      return {
        ...state,
        activity: undefined,
        resumes: state.resumes + 1,
        resumedBy: event.by,
      };

    case 'pass_end': {
      const before = state.passes[event.pass];
      if (!before) return state;
      const complete = event.outcome === 'complete';
      const pass: SyncDebugPass = {
        ...(complete ? completedPass(before) : before),
        ended: { at, outcome: event.outcome },
      };
      const synced = complete && event.pass === 'second';
      return {
        ...state,
        activity: undefined,
        passes: { ...state.passes, [event.pass]: pass },
        ...(synced ? { syncedAt: at } : {}),
      };
    }
  }
}

function runEvent(
  state: SyncDebugState,
  event: RunEvent,
  at: number
): SyncDebugState {
  switch (event.type) {
    case 'paged_start':
      return {
        ...state,
        mode: 'paged',
        pagedReason: event.reason,
        activity: undefined,
        paged: { startedAt: at },
      };

    case 'paged_end': {
      const paged = state.paged ?? { startedAt: at };
      const complete = event.outcome === 'complete';
      return {
        ...state,
        paged: { ...paged, ended: { at, outcome: event.outcome } },
        ...(complete ? { syncedAt: at } : {}),
      };
    }

    case 'interrupted':
      return { ...state, activity: undefined, interruptedAt: at };
  }
}

/**
 * The sync's state after `event`, which happened at `at`. A `run` starts a
 * new state; any other event that names an earlier run or another session
 * (one a restart left settling) leaves `state` as it is.
 */
export function reduceSyncDebug(
  state: SyncDebugState | undefined,
  event: SyncDebugEvent,
  at: number
): SyncDebugState | undefined {
  if (event.type === 'run') {
    return {
      run: event.run,
      key: event.key,
      tab: event.tab,
      startedAt: at,
      streamedFlag: event.streamed,
      calendar: event.calendar,
      mode: event.streamed ? 'streamed' : 'paged',
      resumes: 0,
      passes: {},
      streams: event.history?.streams.slice(-SYNC_DEBUG_STREAMS) ?? [],
      earlier: event.history?.sessions.slice(-SYNC_DEBUG_SESSIONS) ?? [],
    };
  }
  if (!state) return state;

  if (event.type === 'session') {
    if (state.session !== undefined) return state;
    return { ...state, session: event.session };
  }
  if ('session' in event) {
    if (event.session !== state.session) return state;
    return sessionEvent(state, event, at);
  }
  if (event.key !== state.key) return state;
  return runEvent(state, event, at);
}

/** What the view shows of `state` once its session is over. */
export function sessionSummary(state: SyncDebugState): SyncDebugSessionSummary {
  const summary: SyncDebugSessionSummary = {
    number: state.run,
    tab: state.tab,
    startedAt: state.startedAt,
    mode: state.mode,
    calendar: state.calendar,
    passes: {},
  };
  if (state.pagedReason) summary.pagedReason = state.pagedReason;
  if (state.session !== undefined) summary.session = state.session;
  for (const pass of ['first', 'second'] as const) {
    const recorded = state.passes[pass];
    if (!recorded) continue;
    summary.passes[pass] = {
      startedAt: recorded.startedAt,
      ...(recorded.ended ? { ended: recorded.ended } : {}),
    };
  }
  if (state.syncedAt !== undefined) summary.syncedAt = state.syncedAt;
  if (state.interruptedAt !== undefined)
    summary.interruptedAt = state.interruptedAt;
  return summary;
}

/** What browser storage keeps of `state`: its session after the earlier
 * ones, and its streams. */
export function syncDebugHistory(state: SyncDebugState): SyncDebugHistory {
  return {
    sessions: [...state.earlier, sessionSummary(state)].slice(
      -SYNC_DEBUG_SESSIONS
    ),
    streams: state.streams,
  };
}

/** Events after which the stored history changes. */
const STORED_EVENTS: ReadonlySet<SyncDebugEvent['type']> = new Set<
  SyncDebugEvent['type']
>([
  'run',
  'session',
  'pass_start',
  'stream_end',
  'pass_end',
  'paged_start',
  'paged_end',
  'interrupted',
]);

/** This tab, as stored sessions name it. */
export const SYNC_DEBUG_TAB = crypto.randomUUID();

const [syncDebug, setSyncDebug] = createSignal<SyncDebugState>();
/** The user whose sync this tab records, while it records one. */
let recordingUser: string | undefined;
/** The last session this tab numbered, for when storage cannot say. */
let lastRun = 0;
/** Keys this tab gave its runs, across users. */
let runKeys = 0;

/** The leader tab's sync, as far as this tab recorded it. */
export { syncDebug };

/**
 * Whether a signed-in session runs. A sign-out clears the login marker before
 * anything else (`clearLocalAuthSession`), so a sync the sign-out restarts or
 * stops records nothing, and none is stored for the user signing out.
 */
const signedIn = () => hasLoginCookie();

/**
 * Stores `state`'s history for its user. A new run (`claim`) becomes the
 * latest stored session; any other write goes through only while `state`'s
 * session still is, so a tab that lost the lead, or another user's run,
 * never writes over what the session after it stored.
 */
function storeHistory(user: string, state: SyncDebugState, claim: boolean) {
  if (!claim) {
    const latest = readSyncDebugHistory(user)?.sessions.at(-1);
    if (latest?.number !== state.run || latest.tab !== state.tab) return;
  }
  writeSyncDebugHistory(user, syncDebugHistory(state));
}

/** Records `event` as happening now. Never throws. */
export function recordSyncDebug(event: SyncDebugEvent): void {
  try {
    if (!signedIn()) return;
    // Untracked: the sync records from inside effects, which must not
    // come to depend on what they record.
    const before = untrack(syncDebug);
    const state = reduceSyncDebug(before, event, Date.now());
    if (state === before) return;
    setSyncDebug(state);
    if (state && recordingUser !== undefined && STORED_EVENTS.has(event.type))
      storeHistory(recordingUser, state, event.type === 'run');
  } catch {
    // The debug view must never affect cache sync.
  }
}

/**
 * Starts recording a new run of `user`'s sync as the session after the last
 * one browser storage holds for them; returns the run's key for its own
 * events. Another user's history is replaced. Without a signed-in session it
 * records nothing.
 */
export function recordSyncDebugRun(
  user: string,
  streamed: boolean,
  calendar: boolean
): number {
  runKeys += 1;
  const key = runKeys;
  try {
    if (!signedIn()) return key;
    if (recordingUser !== user) lastRun = 0;
    recordingUser = user;
    const history = readSyncDebugHistory(user);
    const stored = history?.sessions.at(-1)?.number ?? 0;
    lastRun = Math.max(lastRun, stored) + 1;
    recordSyncDebug({
      type: 'run',
      run: lastRun,
      key,
      tab: SYNC_DEBUG_TAB,
      streamed,
      calendar,
      ...(history ? { history } : {}),
    });
  } catch {
    // The debug view must never affect cache sync.
  }
  return key;
}

/** Forgets the recorded sync and its stored history (sign-out, once the
 * login marker is cleared). Events the stopping sync still records are
 * dropped. */
export function clearSyncDebug(): void {
  recordingUser = undefined;
  lastRun = 0;
  setSyncDebug(undefined);
  removeSyncDebugHistory();
}
