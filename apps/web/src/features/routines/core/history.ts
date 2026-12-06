export type HistoryResource = { type: 'chat' | 'agent'; id: string };
/** Why a trigger's condition kept a run from starting. */
export type HistorySkip =
  | { reason: 'not_met'; probability: number }
  | { reason: 'unavailable' };
/** How one SDK call a code step made ended. */
export type CallStatus =
  | 'completed'
  | 'failed'
  | 'skipped'
  | 'refused'
  | 'unknown';
/** Why an SDK call failed, as the API or SDK said. */
export type CallError = {
  /** The HTTP status, when a response came back. */
  status?: number;
  code?: string;
  /** At most 200 characters. */
  message?: string;
};
/** One SDK call a code step made, without its arguments or results. */
export type HistoryCall = {
  /** The SDK operation, e.g. `email.archiveThread`. */
  operation: string;
  /** Its generic label, e.g. "Archive Thread". */
  label: string;
  write: boolean;
  status: CallStatus;
  /** Milliseconds after the step started. */
  startedMs: number;
  durationMs?: number;
  /** Why it failed; recorded since runs kept call errors. */
  error?: CallError;
};
/** Every call a code step made, including those past the recorded ones. */
export type HistoryCallTotals = {
  reads: number;
  writes: number;
  /** Calls that failed, also counted as reads or writes. */
  failed: number;
};
/** An Ask AI step in a run. */
export type HistoryAgentStep = {
  path: string;
  kind: 'agent';
  /** How long the step took, setup included; absent on older runs. */
  durationMs?: number;
  error?: string;
  /** Its final reply, at most 400 characters; absent on older runs. */
  reply?: string;
  /** Tools it used in its first turn. */
  toolCalls?: number;
  /** Of those, the calls that changed something; absent when unknown. */
  changes?: number;
};
/** A code step in a run. */
export type HistoryCodeStep = {
  path: string;
  kind: 'code';
  calls: HistoryCall[];
  callsTruncated: boolean;
  /** Absent on runs recorded before steps counted every call. */
  totals?: HistoryCallTotals;
  /** How long the step took, setup and queueing included; absent on older runs. */
  durationMs?: number;
  /** How long it queued for a free slot, recorded when a second or more. */
  waitedMs?: number;
  /** What `main` returned, as JSON. */
  output?: unknown;
  error?: string;
};
/** What one step did in a run, in the order it happened. */
export type HistoryStep = HistoryAgentStep | HistoryCodeStep;
/** The item an event run was about, as it read when the run started. */
export type HistoryItem = {
  /** Such as email, message, task or document. */
  kind: string;
  /** At most 120 characters. */
  title: string;
  /** Who sent it, at most 80 characters, when it has a sender. */
  from?: string;
};
/** What started a run. */
export type HistoryStart =
  | { kind: 'schedule'; schedule: string; timezone: string }
  | { kind: 'event'; event: string; entityId?: string; item?: HistoryItem }
  /** `by` is the person's user id. */
  | { kind: 'manual'; by: string };
/** Whose name a run's code steps wrote under. */
export type CodeActsAs = 'agent' | 'owner';
/** When a run counts as happening, what started it, and the run before it. */
export type HistoryRun = {
  /** The trigger's time, which code reads as the run's time. */
  at: string;
  timezone?: string;
  start: HistoryStart;
  /** When the previous finished run started; absent on the first run. */
  previousAt?: string;
  /** Whom code steps wrote as; absent on runs recorded before the setting. */
  codeActsAs?: CodeActsAs;
};
export type HistoryRecord = {
  id?: string | null;
  resource?: HistoryResource;
  startedAt?: string | null;
  endedAt?: string | null;
  success?: boolean | null;
  skipped?: HistorySkip;
  /** Present for runs of routines with steps. */
  steps?: HistoryStep[];
  /** Present for runs recorded since runs kept what started them. */
  run?: HistoryRun;
  /**
   * The routine configuration the run used. Its step paths only name the
   * same steps in that configuration.
   */
  revision?: number;
  error?: string;
  /** Its owner stopped it before it finished. */
  stopped?: boolean;
  /** The sub-routines the run created that still follow the routine. */
  created?: CreatedRoutine[];
};

/** A routine a run created. */
export type CreatedRoutine = { id: string; name: string };
