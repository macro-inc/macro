/**
 * Streamed cache sync: the contract between the app (which runs passes), the
 * cache hosts (which run streams), and the server stream (which plans each
 * pass's lanes). See docs/architecture/streamed-cache-sync.md. Rust mirrors
 * these shapes with serde camelCase.
 */

/** The sync pass a run streams; the server plans each pass's lanes. */
export type SyncPass = 'first' | 'second';

/** Which host opens the stream: the browser's engine worker or the native
 * app. */
export type SyncPlatform = 'browser' | 'native';

/**
 * Names a stream for the server's traces and logs: the sync it belongs to
 * (a UUID, the same across the sync's stops and passes), its index within
 * that sync, and the host that opened it.
 */
export type SyncClient = {
  session: string;
  stream: number;
  platform: SyncPlatform;
};

export type SyncStartArgs = {
  /** Absolute stream URL. */
  url: string;
  /** Extra request headers (mail cache profile, bearer token). */
  headers: Record<string, string>;
  pass: SyncPass;
  /**
   * Each lane operation's document by name: the app's own field selection.
   * The server leaves out a lane whose operation is missing.
   */
  queries: Readonly<Record<string, string>>;
  /** End the stream after this many pages; the next run resumes. */
  maxPages?: number;
  /** Sync calendar windows in the app's IANA time zone; absent while calendars read REST. */
  calendar?: { timeZone: string };
  /** Leave out lanes that completed at or after this ISO time: they are current for this run. */
  completedSince?: string;
  /** Lanes the server leaves out of this stream. */
  skipLanes?: readonly string[];
  /** Sent in the request body as is. */
  client?: SyncClient;
};

export type SyncLaneRunSummary = {
  id: string;
  pages: number;
  items: number;
  /** Time spent writing this lane's pages into the cache. */
  writeMs: number;
  /** The lane reached laneDone in this run. */
  done: boolean;
  /**
   * Why the lane failed in this run: its `laneError` message, or the page the
   * cache refused. The other lanes carry on; the failed lane keeps its saved
   * state, so the next run resumes it.
   */
  error?: string;
  /**
   * A membership listing's first complete run on this cache judged the
   * cached records of its types no scope lane recorded. Older engines never
   * send it.
   */
  judgment?: SyncJudgment;
};

/**
 * What a listing found among the cached records no scope lane recorded:
 * those it judged, those it kept and why, and those it deleted as no longer
 * the viewer's. A wrong deletion shows here; the record's next read brings
 * it back.
 */
export type SyncJudgment = {
  judged: number;
  keptListed: number;
  keptOutsideFilter: number;
  keptQueuedWrite: number;
  keptRecent: number;
  keptSharedEmail: number;
  keptFenced: number;
  deleted: number;
};

export type SyncRunResult = {
  /**
   * `complete`: every lane finished or failed (see
   * `SyncLaneRunSummary.error`). `maxPages`: the stream reached the pages it
   * asked for. `deadline`: the server ended it at its time limit. Either way
   * the next stream resumes.
   */
  reason: 'complete' | 'maxPages' | 'deadline';
  durationMs: number;
  /** Response bytes read. */
  bytes: number;
  lanes: SyncLaneRunSummary[];
  /**
   * A complete membership listing named records no scope lane delivered, and
   * the run cleared those lanes' watermark: running the pass again fetches
   * them whole now. Older engines never send it.
   */
  refetch?: boolean;
};

export type SyncFailure =
  | { kind: 'busy' }
  | { kind: 'unsupported' }
  | { kind: 'aborted' }
  /** `retryAfterMs`: the response's `Retry-After`, when it gave seconds. */
  | { kind: 'http'; status: number; retryAfterMs?: number }
  /**
   * `class`, when the host knows it: the connection failed (`network`), the
   * body did not decode (`decode`), it ended without the server's end
   * (`truncated`), or the server ended it with an error (`server_end`).
   */
  | {
      kind: 'stream';
      message: string;
      class?: 'network' | 'decode' | 'truncated' | 'server_end';
    }
  /**
   * The host gave the connection up: no response, or no response bytes, for
   * its stall limit (90 s). A healthy stream is never silent that long.
   */
  | { kind: 'stalled' }
  | { kind: 'write'; message: string };

export type SyncRunOutcome =
  | { ok: true; result: SyncRunResult }
  | { ok: false; failure: SyncFailure; partial?: SyncRunResult };

/**
 * One lane's saved state, as the cache stores it with every page it writes and
 * sends it with each stream request (`SyncLaneState` in cache-core).
 */
export type SyncLaneState = {
  id: string;
  /** The server's checkpoint from the last written page of an unfinished
   * pass, sent back to resume it; null when no pass is in progress. Opaque. */
  resume: unknown;
  /** Pages and items written in the lane's current (or last) pass. */
  pages: number;
  items: number;
  /** When the lane's current (or last) pass started (server time). */
  passStartedAt: string | null;
  /** When the lane's last pass completed (the cache's clock, which
   * `SyncStartArgs.completedSince` compares with). */
  completedAt: string | null;
  /** `passStartedAt` of the last completed pass. */
  watermark: string | null;
};

/**
 * The streamed sync, as a cache host offers it (`CacheHost.sync`); absent on
 * hosts that cannot stream. The cache opens the stream and writes it itself.
 */
export interface SyncHost {
  readonly platform: SyncPlatform;
  /** Runs one stream; resolves when it ends, with how. */
  start(args: SyncStartArgs): Promise<SyncRunOutcome>;
  /** Stops the run in progress, if any, and resolves once it has stopped;
   * written pages are kept. */
  stop(): Promise<void>;
  /**
   * Keeps a run in progress from writing these records back: the app changed
   * them outside the cache's writes (an edit made through REST). Resolves
   * whether or not a run exists; never rejects.
   */
  fence(keys: string[]): Promise<void>;
  /**
   * Every lane's saved state, for the sync debug view. Only reads: it never
   * waits for or holds up a run's writes beyond one frame. Resolves
   * `undefined` when this build cannot report it (a native build older than
   * the read); rejects when the cache cannot answer.
   */
  lanes(): Promise<SyncLaneState[] | undefined>;
}
