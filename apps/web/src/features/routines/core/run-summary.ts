import type {
  CallError,
  CreatedRoutine,
  HistoryCall,
  HistoryCodeStep,
  HistoryRecord,
  HistoryStep,
} from './history';
import type { StepDraft } from './routine-steps';
import {
  type RunOutcome,
  runDayKey,
  runDays,
  runOutcome,
  stepAtPath,
} from './step-history';

/** A call that didn't go through: it failed, was refused or never ended. */
export function isProblemCall(call: HistoryCall): boolean {
  return (
    call.status === 'failed' ||
    call.status === 'refused' ||
    call.status === 'unknown'
  );
}

/** A code step's calls in one line: how many, of which kinds, over how long. */
export type CallTally = {
  calls: number;
  writes: number;
  reads: number;
  problems: number;
  /** From the first call's start to the last call's end. */
  elapsedMs?: number;
};

export function callTally(calls: readonly HistoryCall[]): CallTally {
  const writes = calls.filter((call) => call.write).length;
  const ends = calls.map((call) => call.startedMs + (call.durationMs ?? 0));
  const first = Math.min(...calls.map((call) => call.startedMs));
  return {
    calls: calls.length,
    writes,
    reads: calls.length - writes,
    problems: calls.filter(isProblemCall).length,
    ...(calls.length ? { elapsedMs: Math.max(...ends) - first } : {}),
  };
}

/**
 * A code step's calls in one line. Steps recorded with totals count every
 * call, including those past the recorded ones; their recorded calls then
 * cover only part of the step, so their span says nothing of its length.
 */
export function stepTally(step: HistoryCodeStep): CallTally {
  const recorded = callTally(step.calls);
  const totals = step.totals;
  if (!totals) return recorded;
  const { elapsedMs, ...counts } = recorded;
  return {
    ...counts,
    calls: totals.reads + totals.writes,
    writes: totals.writes,
    reads: totals.reads,
    // Totals count failures only; refused and unfinished calls are in the list.
    problems: Math.max(recorded.problems, totals.failed),
    ...(step.callsTruncated || elapsedMs === undefined ? {} : { elapsedMs }),
  };
}

/** A call's error as one line: "conflict: Label exists", or its HTTP status. */
export function callErrorLine(error: CallError): string | undefined {
  const text = [error.code, error.message].filter(Boolean).join(': ');
  return text || undefined;
}

/** Reads of one operation, e.g. twelve `email.getMessage` calls. */
export type ReadGroup = {
  operation: string;
  label: string;
  calls: HistoryCall[];
};

/** The reads that went through, grouped by operation in the order each first ran. */
export function groupReads(calls: readonly HistoryCall[]): ReadGroup[] {
  const groups = new Map<string, ReadGroup>();
  for (const call of calls) {
    if (call.write || isProblemCall(call)) continue;
    const group = groups.get(call.operation);
    if (group) group.calls.push(call);
    else
      groups.set(call.operation, {
        operation: call.operation,
        label: call.label,
        calls: [call],
      });
  }
  return [...groups.values()];
}

/** A step's calls as the writes-first view lists them. */
export type CallsWritesFirst = {
  /** Calls that failed, were refused or never ended, reads included. */
  problems: HistoryCall[];
  /** Writes that went through or were skipped. */
  writes: HistoryCall[];
  reads: ReadGroup[];
};

export function writesFirst(calls: readonly HistoryCall[]): CallsWritesFirst {
  return {
    problems: calls.filter(isProblemCall),
    writes: calls.filter((call) => call.write && !isProblemCall(call)),
    reads: groupReads(calls),
  };
}

/** The first call that didn't go through, and its place among the step's calls. */
export function firstProblemCall(
  calls: readonly HistoryCall[]
): { call: HistoryCall; index: number } | undefined {
  const index = calls.findIndex(isProblemCall);
  const call = calls[index];
  return call ? { call, index } : undefined;
}

/** "Archive Thread" as a sentence: "Archive thread". Acronyms keep their case. */
export function sentenceLabel(label: string): string {
  return label
    .split(' ')
    .map((word, index) =>
      index > 0 && /^[A-Z][a-z]+$/.test(word) ? word.toLowerCase() : word
    )
    .join(' ');
}

/** One thing a run did, for its "What it did" list. */
export type RunAction =
  | { kind: 'write'; operation: string; label: string; count: number }
  | { kind: 'askedAi' }
  | { kind: 'created'; routine: CreatedRoutine };

/**
 * What a run changed: its code's writes that went through, grouped by
 * operation, its Ask AI step, and the routines it created.
 */
export function runActions(record: HistoryRecord): RunAction[] {
  const writes = new Map<string, RunAction & { kind: 'write' }>();
  let askedAi = false;
  for (const step of record.steps ?? []) {
    if (step.kind === 'agent') {
      // An Ask AI step known to have changed nothing did nothing to list.
      askedAi ||= !step.error && step.changes !== 0;
      continue;
    }
    for (const call of step.calls) {
      if (!call.write || call.status !== 'completed') continue;
      const write = writes.get(call.operation);
      if (write) write.count += 1;
      else
        writes.set(call.operation, {
          kind: 'write',
          operation: call.operation,
          label: sentenceLabel(call.label),
          count: 1,
        });
    }
  }
  // Runs from before steps were recorded only asked their agent.
  if (!record.steps && record.resource && record.success) askedAi = true;
  return [
    ...writes.values(),
    ...(askedAi ? [{ kind: 'askedAi' as const }] : []),
    ...(record.created ?? []).map((routine) => ({
      kind: 'created' as const,
      routine,
    })),
  ];
}

/** The runs a filter chip shows. Skipped includes runs that changed nothing. */
export type RunFilter = 'all' | 'acted' | 'failed' | 'skipped';

export const RUN_FILTERS: readonly RunFilter[] = [
  'all',
  'acted',
  'failed',
  'skipped',
];

/** The chip a run's outcome counts under; running and stopped runs only show in All. */
function filterOf(outcome: RunOutcome): RunFilter | undefined {
  if (outcome === 'succeeded') return 'acted';
  if (outcome === 'failed') return 'failed';
  if (outcome === 'skipped' || outcome === 'nothing') return 'skipped';
  return undefined;
}

export function matchesFilter(
  record: HistoryRecord,
  filter: RunFilter
): boolean {
  return filter === 'all' || filterOf(runOutcome(record)) === filter;
}

/** How many runs each chip shows. */
export function filterCounts(
  records: readonly HistoryRecord[]
): Record<RunFilter, number> {
  const counts = { all: records.length, acted: 0, failed: 0, skipped: 0 };
  for (const record of records) {
    const filter = filterOf(runOutcome(record));
    if (filter) counts[filter] += 1;
  }
  return counts;
}

/** One value a step returned, as the preview shows it. */
export type OutputValue =
  | { kind: 'text'; text: string }
  | { kind: 'number'; value: number }
  | { kind: 'boolean'; value: boolean }
  | { kind: 'none' }
  | { kind: 'list'; count: number }
  | { kind: 'record'; count: number };

/** What a step returned, as a short list of named values. */
export type OutputPreview =
  | { kind: 'value'; value: OutputValue }
  | {
      kind: 'fields';
      fields: { key: string; label: string; value: OutputValue }[];
      /** Fields past the ones shown. */
      more: number;
    };

/** Fields of a returned object shown before "and N more". */
export const OUTPUT_FIELDS = 8;
/** Characters of a returned string shown in the preview. */
const OUTPUT_TEXT = 200;

function outputValue(value: unknown): OutputValue {
  if (value === null || value === undefined) return { kind: 'none' };
  if (typeof value === 'string')
    return {
      kind: 'text',
      text:
        value.length > OUTPUT_TEXT ? `${value.slice(0, OUTPUT_TEXT)}…` : value,
    };
  if (typeof value === 'number') return { kind: 'number', value };
  if (typeof value === 'boolean') return { kind: 'boolean', value };
  if (Array.isArray(value)) return { kind: 'list', count: value.length };
  if (typeof value === 'object')
    return { kind: 'record', count: Object.keys(value).length };
  return { kind: 'text', text: String(value) };
}

/** A field name as words: `needsReply` and `needs_reply` read "Needs reply". */
export function fieldLabel(key: string): string {
  const words = key
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/[_-]+/g, ' ')
    .trim()
    .toLowerCase();
  return words ? words[0].toUpperCase() + words.slice(1) : key;
}

export function outputPreview(output: unknown): OutputPreview {
  if (
    typeof output !== 'object' ||
    output === null ||
    Array.isArray(output) ||
    !Object.keys(output).length
  )
    return { kind: 'value', value: outputValue(output) };
  const entries = Object.entries(output);
  return {
    kind: 'fields',
    fields: entries.slice(0, OUTPUT_FIELDS).map(([key, value]) => ({
      key,
      label: fieldLabel(key),
      value: outputValue(value),
    })),
    more: Math.max(0, entries.length - OUTPUT_FIELDS),
  };
}

/** A step of a run: one that ran, or one the run never reached. */
export type RunStepView =
  | { kind: 'ran'; index: number; step: HistoryStep; planned?: StepDraft }
  | { kind: 'notRun'; index: number; planned: StepDraft };

/**
 * A run's steps in order. A run that failed or was stopped lists the steps
 * it never reached, when the routine still has the configuration it ran.
 * A run from before steps were recorded that asked its agent shows that step.
 */
export function runSteps(
  record: HistoryRecord,
  planned: StepDraft[] | undefined
): RunStepView[] {
  const ran: RunStepView[] = (record.steps ?? []).map((step, index) => ({
    kind: 'ran',
    index: Number.isInteger(Number(step.path)) ? Number(step.path) : index,
    step,
    planned: stepAtPath(planned, step.path),
  }));
  if (!record.steps && record.resource)
    ran.push({
      kind: 'ran',
      index: 0,
      step: {
        path: '0',
        kind: 'agent',
        ...(record.success === false && record.error
          ? { error: record.error }
          : {}),
      },
    });
  const ended = record.success === false || record.stopped;
  if (!ended || !planned || record.skipped) return ran;
  const reached = Math.max(-1, ...ran.map((step) => step.index));
  return [
    ...ran,
    ...planned.slice(reached + 1).map(
      (step, offset): RunStepView => ({
        kind: 'notRun',
        index: reached + 1 + offset,
        planned: step,
      })
    ),
  ];
}

/** A step's name from the configuration the run used, when the routine still has it. */
export function stepTitle(
  view: RunStepView,
  kind: 'code' | 'agent'
): string | undefined {
  const planned = view.planned;
  if (!planned || planned.kind !== kind) return undefined;
  if (planned.kind === 'code') return planned.title.trim() || undefined;
  return planned.instructions.trim().split('\n')[0]?.trim() || undefined;
}

/** The step a run failed at, with the call that failed it, if a call did. */
export function failurePoint(record: HistoryRecord):
  | {
      index: number;
      step: HistoryStep;
      call?: { call: HistoryCall; index: number };
    }
  | undefined {
  const steps = record.steps ?? [];
  const position = steps.findIndex((step) => Boolean(step.error));
  const step = steps[position];
  if (!step) return undefined;
  return {
    index: Number.isInteger(Number(step.path)) ? Number(step.path) : position,
    step,
    ...(step.kind === 'code' ? { call: firstProblemCall(step.calls) } : {}),
  };
}

/** A row of the runs list: a run, or the skips folded under the one before them. */
export type RunListEntry =
  | { kind: 'run'; key: string; record: HistoryRecord }
  | {
      kind: 'moreSkipped';
      key: string;
      records: HistoryRecord[];
      /** Whether its runs are listed below it. */
      open: boolean;
    };

/** A run's key in the list: its id, or for a run still starting, when and where it sits. */
function runKey(record: HistoryRecord, index: number): string {
  return record.id ?? `running:${record.startedAt ?? ''}:${index}`;
}

/**
 * Runs as list rows. Of three or more consecutive skips the first shows, and
 * the rest fold into one row after it, listed below that row while `isOpen`
 * holds for the runs in it. `lead` says how many runs after the first stay
 * listed ahead of the fold (runs someone is looking at). Two left in a row
 * both show: folding one would save no row. A fold is keyed by its oldest
 * run, so a newer skip arriving above it keeps its row.
 */
export function foldSkips(
  records: readonly HistoryRecord[],
  isOpen: (folded: readonly HistoryRecord[]) => boolean,
  fold = true,
  lead: (after: readonly HistoryRecord[]) => number = () => 0
): RunListEntry[] {
  const groups: HistoryRecord[][] = [];
  for (const record of records) {
    const group = groups.at(-1);
    if (fold && record.skipped && group?.[0]?.skipped) group.push(record);
    else groups.push([record]);
  }
  const entries: RunListEntry[] = [];
  let index = 0;
  const listRun = (record: HistoryRecord) => {
    entries.push({ kind: 'run', key: runKey(record, index), record });
    index += 1;
  };
  for (const [first, ...after] of groups) {
    if (!first) continue;
    const listed = Math.min(lead(after), after.length);
    const rest = after.slice(listed);
    listRun(first);
    after.slice(0, listed).forEach(listRun);
    if (rest.length < 2) {
      rest.forEach(listRun);
      continue;
    }
    const oldest = rest.at(-1) ?? first;
    const key = `skips:${runKey(oldest, index + rest.length - 1)}`;
    const open = isOpen(rest);
    entries.push({ kind: 'moreSkipped', key, records: rest, open });
    for (const record of rest) {
      if (open) listRun(record);
      else index += 1;
    }
  }
  return entries;
}

/**
 * How many runs to fold for a page of the first `shown`: on through the skips
 * the page stops in, so the page edge never changes a fold's runs or key, but
 * only within that day, where folds end.
 */
export function foldReach(
  records: readonly HistoryRecord[],
  shown: number,
  now = new Date()
): number {
  const last = records[shown - 1];
  if (!last?.skipped) return shown;
  const day = runDayKey(last, now);
  const continuesFold = (record: HistoryRecord | undefined) =>
    record ? Boolean(record.skipped) && runDayKey(record, now) === day : false;
  let end = shown;
  while (continuesFold(records[end])) end += 1;
  return end;
}

/**
 * Where a page of the first `shown` runs ends: one run further when it would
 * stop on the first of three or more skips in a row, so the fold under that
 * skip lists a run and shows its row.
 */
export function pageEnd(
  records: readonly HistoryRecord[],
  shown: number,
  now = new Date()
): number {
  const last = records[shown - 1];
  if (!last?.skipped) return shown;
  const day = runDayKey(last, now);
  const inRun = (record: HistoryRecord | undefined) =>
    record ? Boolean(record.skipped) && runDayKey(record, now) === day : false;
  const leadsFold =
    !inRun(records[shown - 2]) &&
    inRun(records[shown]) &&
    inRun(records[shown + 1]);
  return leadsFold ? shown + 1 : shown;
}

/**
 * The runs folded with `record` where skips fold, with `lead` as the list
 * there keeps runs ahead of its folds, or none when it shows on its own.
 */
export function foldedWith(
  records: readonly HistoryRecord[],
  record: HistoryRecord,
  lead: (after: readonly HistoryRecord[]) => number,
  now = new Date()
): readonly HistoryRecord[] {
  const day = runDays(records, now).find((each) =>
    each.records.includes(record)
  );
  const fold = foldSkips(day?.records ?? [], () => false, true, lead).find(
    (entry) => entry.kind === 'moreSkipped' && entry.records.includes(record)
  );
  return fold?.kind === 'moreSkipped' ? fold.records : [];
}

/** The run shown before anyone chooses one: the newest that wasn't skipped, else the newest. */
export function defaultRun(
  records: readonly HistoryRecord[]
): HistoryRecord | undefined {
  return (
    records.find((record) => record.id && !record.skipped) ??
    records.find((record) => record.id)
  );
}
