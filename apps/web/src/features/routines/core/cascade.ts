import { match } from 'ts-pattern';
import type {
  BlockReason,
  CascadeVia,
  CausedBy,
  HistoryBlock,
} from './history';

/**
 * A routine as a chain shows it to its reader: their own by id and name;
 * anyone else's only as someone else's, with nothing that names it or them.
 */
export type ChainRoutine = {
  /** Only for the reader's own routines. */
  routineId?: string;
  /** Its name, when the reader owns it. */
  name?: string;
  /** Someone else owns it. */
  others?: boolean;
  /** It was deleted since. */
  deleted?: boolean;
  /** Its run, once one started: its history record's id. */
  runId?: string;
};

/** One run in a chain that another run started, or kept from starting. */
export type ChainRun = ChainRoutine & {
  /** The lineage row; a refused trigger's history record has this id. */
  id: string;
  /** The run that started it; absent when that run isn't shown. */
  parentRunId?: string;
  /** Only when the reader owns the parent's routine. */
  parentRoutineId?: string;
  depth: number;
  via: CascadeVia;
  outcome: 'admitted' | BlockReason;
  /** Further refused triggers folded into this one. */
  blockedCount: number;
  createdAt: string;
};

/** A run's chain of routines: its first run and every run started since. */
export type RunChain = {
  cascadeId: string;
  /** The chain's first run, which nothing started. */
  root: ChainRoutine;
  /**
   * The reader's runs, the runs that started them and the runs they started,
   * oldest first. The rest of the chain is only counted, in `hiddenRuns`.
   */
  runs: ChainRun[];
  hiddenRuns: number;
};

/** A run in the chain's tree, with the runs it started under it. */
export type ChainNode = {
  /** The run's lineage row id, or the chain's id for its first run. */
  key: string;
  routine: ChainRoutine;
  /** Absent for the chain's first run. */
  run?: ChainRun;
  children: ChainNode[];
  /**
   * On the first run only: shown runs whose parent is hidden, which hang
   * under it behind the hidden runs.
   */
  detached: ChainNode[];
};

/**
 * The chain as a tree from its first run. Each run sits under the run that
 * started it, oldest first. A run whose parent isn't shown (someone else's
 * run, or beyond the bounded read) hangs under the first run as detached, so
 * none is lost.
 */
export function chainTree(chain: RunChain): ChainNode {
  const root: ChainNode = {
    key: chain.cascadeId,
    routine: chain.root,
    children: [],
    detached: [],
  };
  const byRunId = new Map<string, ChainNode>([
    [chain.root.runId ?? chain.cascadeId, root],
  ]);
  const nodes = chain.runs.map((run) => {
    const node: ChainNode = {
      key: run.id,
      routine: run,
      run,
      children: [],
      detached: [],
    };
    if (run.runId) byRunId.set(run.runId, node);
    return node;
  });
  for (const node of nodes) {
    const parentRunId = node.run?.parentRunId;
    const parent = parentRunId ? byRunId.get(parentRunId) : undefined;
    // A run never sits under itself, whatever the data says.
    if (parent && parent !== node) parent.children.push(node);
    else root.detached.push(node);
  }
  return root;
}

/** The routine of a run the chain shows, by the run's id. */
export function chainRoutineOfRun(
  chain: RunChain,
  runId: string
): ChainRoutine | undefined {
  if (chain.root.runId === runId) return chain.root;
  return chain.runs.find((run) => run.runId === runId);
}

/** The runs a run started, or was kept from starting, oldest first. */
export function runsStartedBy(chain: RunChain, runId: string): ChainRun[] {
  return chain.runs.filter((run) => run.parentRunId === runId);
}

/**
 * Whether a chain node is the run a page shows: its history record id is the
 * run's id, and a "Not started" record's id is its lineage row's.
 */
export function isChainNodeFor(node: ChainNode, recordId: string): boolean {
  return node.routine.runId === recordId || node.run?.id === recordId;
}

/**
 * A routine in a chain by what its reader may know: its name when theirs,
 * else only that it is someone else's, or that it's gone.
 */
export function chainRoutineName(routine: ChainRoutine): string {
  if (routine.name) return routine.name;
  if (routine.deleted) return 'a deleted routine';
  if (routine.others) return 'someone else’s routine';
  return 'a routine';
}

/** "3 more runs" for the part of the chain the reader isn't shown. */
export function hiddenRunsLabel(count: number): string {
  return count === 1 ? '1 more run' : `${count} more runs`;
}

/** A "Not started" record's title: why its trigger started nothing. */
export function blockTitle(reason: BlockReason): string {
  return `Not started: ${blockReasonLabel(reason)}`;
}

/** Why a trigger started nothing, in a few words. */
function blockReasonLabel(reason: BlockReason): string {
  return match(reason)
    .with('cycle', () => 'loop')
    .with('depth', () => 'chain too long')
    .with('fan_out', () => 'too many started by one run')
    .with('cascade_size', () => 'chain too large')
    .with('automated_budget', () => 'hourly limit for agents and routines')
    .exhaustive();
}

/** "1st", "2nd", "3rd", "7th". */
function ordinal(value: number): string {
  const suffix = {
    one: 'st',
    two: 'nd',
    few: 'rd',
    other: 'th',
    zero: 'th',
    many: 'th',
  }[new Intl.PluralRules('en-US', { type: 'ordinal' }).select(value)];
  return `${value}${suffix}`;
}

/**
 * The routines of a loop, first to this one, e.g. "Triage inbox → Notify
 * team → Triage inbox". Empty when the record names no chain.
 */
export function loopPath(
  block: HistoryBlock,
  /** This routine's id, which closes the loop. */
  routineId: string,
  name: (routineId: string) => string
): string {
  if (block.path.length === 0) return '';
  return [...block.path, routineId].map(name).join(' → ');
}

/**
 * Why a trigger started nothing, in full: the loop it would have closed or
 * the limit it reached, and how many more triggers it stands for.
 */
export function describeBlock(
  block: HistoryBlock,
  /** This routine's id. */
  routineId: string,
  /** A routine's name by id, or how to refer to one the reader can't see. */
  name: (routineId: string) => string
): string {
  const limit = block.limit;
  const sentences: string[] = match(block.reason)
    .with('cycle', () => {
      const path = loopPath(block, routineId, name);
      return [
        ...(path ? [`${path}.`] : []),
        'This routine was already part of the chain that triggered it.',
      ];
    })
    .with('depth', () => [
      limit === undefined
        ? 'The chain that triggered it was as long as a chain can be.'
        : `A chain can run through ${limit + 1} routines. This would have been the ${ordinal(limit + 2)}.`,
    ])
    .with('fan_out', () => {
      const parent = block.causedBy
        ? `The run of ${name(block.causedBy.routineId)}`
        : 'The run that triggered it';
      return [
        limit === undefined
          ? `${parent} had already started as many runs as one run can.`
          : `${parent} had already started ${limit} runs, the most one run can.`,
      ];
    })
    .with('cascade_size', () => [
      limit === undefined
        ? 'This chain had already run as many times as a chain can.'
        : `This chain had already run ${limit} times, the most a chain can.`,
    ])
    .with('automated_budget', () => [
      limit === undefined
        ? 'This routine already ran as many times in the last hour as agents, bots and other routines can start it.'
        : `This routine already ran ${limit} ${limit === 1 ? 'time' : 'times'} in the last hour, the most that agents, bots and other routines can start it.`,
    ])
    .exhaustive();
  const more = block.count - 1;
  if (more > 0)
    sentences.push(
      more === 1
        ? '1 more trigger was dropped.'
        : `${more} more triggers were dropped.`
    );
  if (block.reason === 'automated_budget')
    sentences.push('People’s changes still start it.');
  return sentences.join(' ');
}

/** A chain entry's state in a word or two: how it ended, or why it didn't start. */
export function chainOutcomeLabel(run: ChainRun): string {
  if (run.outcome === 'admitted') return run.runId ? 'started' : 'waiting';
  const total = run.blockedCount + 1;
  const reason = blockReasonLabel(run.outcome);
  return total > 1
    ? `not started: ${reason} (${total} times)`
    : `not started: ${reason}`;
}

/** How a trigger in a chain came, as a clause. */
export function viaLabel(via: CascadeVia): string {
  return match(via)
    .with('event', () => 'by a change it made')
    .with('run_now', () => 'with Run now')
    .with('once', () => 'on a time it set')
    .exhaustive();
}

/** "Started by Triage inbox", from the routine whose run started a run. */
export function startedByLine(cause: CausedBy, name: (id: string) => string) {
  return `Started by ${name(cause.routineId)}`;
}

/** Runs an hour agents and other routines may start a routine by default. */
export const DEFAULT_AUTOMATED_RUNS = 20;
/** The most runs an hour the setting allows. */
export const MAX_AUTOMATED_RUNS = 120;

/**
 * How many runs agents, bots and other routines may start of a routine, as
 * the routine stores it. Absent means the default.
 */
export type AutomatedRuns =
  | { kind: 'per_hour'; runs: number }
  | { kind: 'never' };

/** The setting's choices: the default, a number of its owner's, or never. */
export type AutomatedRunsChoice = 'default' | 'custom' | 'never';

export function automatedRunsChoice(
  value: AutomatedRuns | undefined
): AutomatedRunsChoice {
  if (!value) return 'default';
  if (value.kind === 'never') return 'never';
  return value.runs === DEFAULT_AUTOMATED_RUNS ? 'default' : 'custom';
}

/** A typed number of runs an hour, whole and within the allowed range. */
export function clampAutomatedRuns(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_AUTOMATED_RUNS;
  return Math.min(MAX_AUTOMATED_RUNS, Math.max(1, Math.round(value)));
}

/**
 * The stored value for a choice. The default is stored as its number, since
 * an update that leaves the setting out keeps the stored one.
 */
export function automatedRunsFor(
  choice: AutomatedRunsChoice,
  runs: number
): AutomatedRuns {
  return match(choice)
    .returnType<AutomatedRuns>()
    .with('default', () => ({ kind: 'per_hour', runs: DEFAULT_AUTOMATED_RUNS }))
    .with('never', () => ({ kind: 'never' }))
    .with('custom', () => ({
      kind: 'per_hour',
      runs: clampAutomatedRuns(runs),
    }))
    .exhaustive();
}

/** The setting in a line, e.g. "Up to 20 an hour". */
export function describeAutomatedRuns(value: AutomatedRuns | undefined) {
  if (value?.kind === 'never') return 'Only people’s changes start it';
  const runs = value?.runs ?? DEFAULT_AUTOMATED_RUNS;
  return `Up to ${runs} ${runs === 1 ? 'run' : 'runs'} an hour`;
}
