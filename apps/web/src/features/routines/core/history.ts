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
};
/** What one step did in a run, in the order it happened. */
export type HistoryStep =
  | { path: string; kind: 'agent'; error?: string }
  | {
      path: string;
      kind: 'code';
      calls: HistoryCall[];
      callsTruncated: boolean;
      /** What `main` returned, as JSON. */
      output?: unknown;
      error?: string;
    };
/** The run of another routine that started a run, or tried to. */
export type CausedBy = { routineId: string; runId: string };
/**
 * What started a run. `causedBy` is the other routine's run behind the event,
 * the run now or the once trigger, when one was.
 */
export type HistoryStart = (
  | { kind: 'schedule'; schedule: string; timezone: string }
  | { kind: 'event'; event: string; entityId?: string }
  /** `by` is the person's user id. */
  | { kind: 'manual'; by: string }
) & { causedBy?: CausedBy };
/** A run's place in its chain of routines. */
export type HistoryCascade = {
  /** The chain: the id of its first run. */
  id: string;
  /** Hops from the chain's first run: 0 for the first. */
  depth: number;
};
/** Why a cycle or a limit kept a trigger from starting a run. */
export type BlockReason =
  | 'cycle'
  | 'depth'
  | 'fan_out'
  | 'cascade_size'
  | 'automated_budget';
/** How a trigger in a chain came: an event, run now, or a once trigger. */
export type CascadeVia = 'event' | 'run_now' | 'once';
/** A trigger a cycle or a limit kept from starting ("Not started"). */
export type HistoryBlock = {
  reason: BlockReason;
  /** Absent for an agent's or a bot's change that named no run. */
  causedBy?: CausedBy;
  /** The chain's routines, first to the triggering run's; may be empty. */
  path: string[];
  via?: CascadeVia;
  event?: string;
  entityId?: string;
  /** The limit reached; absent for a cycle. */
  limit?: number;
  /** Triggers folded into this record: 1 for the first. */
  count: number;
};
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
  /** Its chain of routines; absent on runs recorded before chains. */
  cascade?: HistoryCascade;
};
export type HistoryRecord = {
  id?: string | null;
  resource?: HistoryResource;
  startedAt?: string | null;
  endedAt?: string | null;
  success?: boolean | null;
  skipped?: HistorySkip;
  /** A cycle or a limit kept the trigger from starting a run. */
  blocked?: HistoryBlock;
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
