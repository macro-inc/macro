/**
 * Where each lane of a pass stands, for the sync debug view: every lane of
 * the pass in the catalog's load order (`lane-order.ts`), its status from the
 * state the cache saved with its last written page (`SyncHost.lanes`), and
 * what this tab recorded of the pass's streams (`sync-debug.ts`) for what the
 * saved state does not hold: failures, skipped lanes and write time.
 *
 * "This pass" is measured from the pass's start, the `completedSince` its
 * streams send, on the clock the cache stamps `completedAt` with: a lane
 * completed since is done in this pass, as the server sees it.
 */
import type { SyncLaneState, SyncPass } from '@graphql-cache/sync-protocol';
import { SYNC_LANE_ORDER } from './lane-order';
import type {
  SyncDebugLane,
  SyncDebugPass,
  SyncDebugSessionSummary,
  SyncDebugState,
} from './sync-debug';

export type SyncLaneProgress =
  | 'not_started'
  /** A pass of the lane has written pages and not completed. */
  | 'in_progress'
  /** Completed at or after the pass's start. */
  | 'done'
  /** Last completed before the pass's start, or with no start known. */
  | 'done_earlier'
  /** Failed in this pass; the pass runs it again. */
  | 'failed'
  /** Failed often enough that this pass leaves it out. */
  | 'skipped'
  /** Calendar windows, while this sync does not sync calendars. */
  | 'off';

export type SyncLaneRow = {
  /** A lane id, or `<prefix>-*` for a calendar group. */
  id: string;
  status: SyncLaneProgress;
  /** Saved pages and items of the lane's current (or last) pass; for a
   * calendar group, over its windows in this pass. */
  pages: number;
  items: number;
  /** When it last completed; a calendar group's latest window. */
  completedAt?: number;
  watermark?: string;
  /** A calendar group's windows done in this pass, and in progress. */
  windows?: { done: number; inProgress: number };
  /** From this tab's recorded streams of the pass. */
  writeMs?: number;
  failures: number;
  error?: string;
};

/** The pass's start a lane's status is measured from, and where it comes
 * from. */
export type SyncPassStart = {
  at: number;
  /** The session whose pass it is. */
  session: number;
  /** The pass ended complete. */
  complete: boolean;
  /** This tab's record of the pass, when this tab runs it. */
  recorded?: SyncDebugPass;
};

export type PassLaneInput = {
  pass: SyncPass;
  /** Saved lane state; `undefined` until read, or when the host cannot
   * report it. */
  saved: readonly SyncLaneState[] | undefined;
  start: SyncPassStart | undefined;
  /** Whether the sync syncs calendar windows; `undefined` when unknown. */
  calendar: boolean | undefined;
};

/**
 * The start of `pass` that lanes are measured from: this tab's session's,
 * once it began the pass; otherwise the latest earlier session that began it
 * (`sessions`, oldest first: what this tab, or the tab that leads, stored).
 * A reloaded page thus measures from the session before the reload until its
 * own session begins the pass.
 */
export function syncPassStart(
  pass: SyncPass,
  state: SyncDebugState | undefined,
  sessions: readonly SyncDebugSessionSummary[]
): SyncPassStart | undefined {
  const recorded = state?.passes[pass];
  if (state && recorded) {
    return {
      at: recorded.startedAt,
      session: state.run,
      complete: recorded.ended?.outcome === 'complete',
      recorded,
    };
  }
  for (const session of [...sessions].reverse()) {
    const stored = session.passes[pass];
    if (!stored) continue;
    return {
      at: stored.startedAt,
      session: session.number,
      complete: stored.ended?.outcome === 'complete',
    };
  }
  return undefined;
}

const parseTime = (iso: string | null): number | undefined => {
  if (iso === null) return undefined;
  const at = Date.parse(iso);
  return Number.isNaN(at) ? undefined : at;
};

/**
 * Whether a pass of the lane has written pages it has not completed: it
 * holds the server's checkpoint, or (a lane that cannot resume, such as a
 * calendar window or one listed whole every run) it counts pages of a pass
 * other than its last completed one.
 */
function inProgress(lane: SyncLaneState): boolean {
  if (lane.resume !== null && lane.resume !== undefined) return true;
  return lane.pages > 0 && lane.passStartedAt !== lane.watermark;
}

/** A lane's status from its saved state alone. */
function savedStatus(
  lane: SyncLaneState,
  passStart: number | undefined
): SyncLaneProgress {
  if (inProgress(lane)) return 'in_progress';
  const completedAt = parseTime(lane.completedAt);
  if (completedAt === undefined) return 'not_started';
  if (passStart !== undefined && completedAt >= passStart) return 'done';
  return 'done_earlier';
}

/** A lane's status from this tab's recorded streams alone (no saved state). */
function recordedStatus(lane: SyncDebugLane | undefined): SyncLaneProgress {
  if (!lane) return 'not_started';
  if (lane.status === 'done') return 'done';
  if (lane.status === 'pending') {
    return lane.pages > 0 ? 'in_progress' : 'not_started';
  }
  return lane.status;
}

/** `status` unless the recorded streams failed or skipped the lane, which
 * shows until it is done. */
function withRecordedTrouble(
  status: SyncLaneProgress,
  recorded: readonly SyncDebugLane[]
): SyncLaneProgress {
  if (status === 'done' || status === 'off') return status;
  if (recorded.some((lane) => lane.status === 'skipped')) return 'skipped';
  if (recorded.some((lane) => lane.status === 'failed')) return 'failed';
  return status;
}

/** Write time, failures and the first error of `recorded`. */
function recordedFacts(
  recorded: readonly SyncDebugLane[]
): Pick<SyncLaneRow, 'writeMs' | 'failures' | 'error'> {
  if (recorded.length === 0) return { failures: 0 };
  const facts: Pick<SyncLaneRow, 'writeMs' | 'failures' | 'error'> = {
    writeMs: recorded.reduce((sum, lane) => sum + lane.writeMs, 0),
    failures: recorded.reduce((sum, lane) => sum + lane.failures, 0),
  };
  const error = recorded.find((lane) => lane.error !== undefined)?.error;
  if (error !== undefined) facts.error = error;
  return facts;
}

function laneRow(
  id: string,
  input: PassLaneInput,
  recordedLanes: readonly SyncDebugLane[]
): SyncLaneRow {
  const saved = input.saved?.find((lane) => lane.id === id);
  const recorded = recordedLanes.filter((lane) => lane.id === id);
  const status = input.saved
    ? saved
      ? savedStatus(saved, input.start?.at)
      : 'not_started'
    : recordedStatus(recorded[0]);
  const row: SyncLaneRow = {
    id,
    status: withRecordedTrouble(status, recorded),
    pages: saved?.pages ?? recorded[0]?.pages ?? 0,
    items: saved?.items ?? recorded[0]?.items ?? 0,
    ...recordedFacts(recorded),
  };
  const completedAt = parseTime(saved?.completedAt ?? null);
  if (completedAt !== undefined) row.completedAt = completedAt;
  if (saved?.watermark) row.watermark = saved.watermark;
  return row;
}

/**
 * One row for a calendar group's windows. The server names a stream's
 * windows `<prefix>-0`, `-1`, … in the order it plans them, leaving out the
 * months the cache already holds, so an id is not the same month from one
 * stream to the next: the row counts windows, not months. Nor can it tell
 * how many windows the pass still plans (between windows, or after a
 * stream stopped inside the group, every saved window can be complete), so
 * the group is done only once the pass has completed with no window in
 * progress, as one whose months the cache already held plans none. Until
 * then a group with windows in this pass is in progress.
 */
function calendarRow(
  prefix: string,
  input: PassLaneInput,
  recordedLanes: readonly SyncDebugLane[]
): SyncLaneRow {
  const inGroup = (id: string) => id.startsWith(`${prefix}-`);
  const saved = input.saved?.filter((lane) => inGroup(lane.id)) ?? [];
  const recorded = recordedLanes.filter((lane) => inGroup(lane.id));
  const windows = input.saved
    ? saved.map((lane) => ({
        status: savedStatus(lane, input.start?.at),
        pages: lane.pages,
        items: lane.items,
      }))
    : recorded.map((lane) => ({
        status: recordedStatus(lane),
        pages: lane.pages,
        items: lane.items,
      }));
  const count = (status: SyncLaneProgress) =>
    windows.filter((window) => window.status === status).length;
  const done = count('done');
  const running = count('in_progress');

  let status: SyncLaneProgress;
  if (input.calendar === false) status = 'off';
  else if (running === 0 && input.start?.complete) status = 'done';
  else if (running > 0 || done > 0) status = 'in_progress';
  else if (count('done_earlier') > 0) status = 'done_earlier';
  else status = 'not_started';

  const thisPass = windows.filter(
    (window) => window.status === 'done' || window.status === 'in_progress'
  );
  const row: SyncLaneRow = {
    id: `${prefix}-*`,
    status: withRecordedTrouble(status, recorded),
    pages: thisPass.reduce((sum, window) => sum + window.pages, 0),
    items: thisPass.reduce((sum, window) => sum + window.items, 0),
    windows: { done, inProgress: running },
    ...recordedFacts(recorded),
  };
  const completed = saved
    .map((lane) => parseTime(lane.completedAt))
    .filter((at) => at !== undefined);
  if (completed.length > 0) row.completedAt = Math.max(...completed);
  return row;
}

/** Whether a catalog lane of either pass is `id`, or a calendar group
 * holds it. */
function isListed(id: string): boolean {
  return Object.values(SYNC_LANE_ORDER).some((entries) =>
    entries.some((entry) =>
      typeof entry === 'string'
        ? entry === id
        : id.startsWith(`${entry.calendar}-`)
    )
  );
}

/**
 * Every lane of `input.pass` in load order, then any lane this tab's streams
 * reported that the order does not list (one newer than this build).
 */
export function passLaneRows(input: PassLaneInput): SyncLaneRow[] {
  const recorded = input.start?.recorded?.lanes ?? [];
  const rows = SYNC_LANE_ORDER[input.pass].map((entry) =>
    typeof entry === 'string'
      ? laneRow(entry, input, recorded)
      : calendarRow(entry.calendar, input, recorded)
  );
  for (const lane of recorded) {
    if (!isListed(lane.id)) rows.push(laneRow(lane.id, input, recorded));
  }
  return rows;
}

/** Saved lanes no pass's order lists: lanes the server no longer runs, or
 * runs newer than this build's list. */
export function unlistedSavedLanes(
  saved: readonly SyncLaneState[]
): SyncLaneState[] {
  return saved.filter((lane) => !isListed(lane.id));
}

/** Lanes done in the pass, of those it runs (`off` ones aside). */
export function lanesDone(rows: readonly SyncLaneRow[]): {
  done: number;
  total: number;
} {
  return {
    done: rows.filter((row) => row.status === 'done').length,
    total: rows.filter((row) => row.status !== 'off').length,
  };
}
