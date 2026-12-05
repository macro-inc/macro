/**
 * What failed, as the agent's records keep it: a script, a handler or a
 * wake, the class of its failure, and our own fixed words for that class.
 * Nothing is copied from an error, a page or a response, so a record (or a
 * request built from one) can't carry words a page put there.
 */
import type { Executed } from '@macro-inc/muppet/core/code';
import type { SpanRecord } from '@macro-inc/muppet/utilities/telemetry';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { match } from 'ts-pattern';
import { z } from 'zod';
import { wakeIdAttribute } from '../../agent/wake.ts';
import { type Disk, jsonLine, parseLines } from '../../context/disk.ts';
import { dayOf } from '../jobs/wakes.ts';

/** Why it failed, as a class. Never the error's text. */
export const errorClasses = [
  /** A script's own classes (muppet's `Executed.reason`). */
  'type_errors',
  'no_main',
  'load_failed',
  'threw',
  /** Stopped at its time limit. */
  'timed_out',
  /** A script's process that ended without a result. */
  'crashed',
] as const;
export type ErrorClass = (typeof errorClasses)[number];

/** What failed. */
export const failedKinds = ['script', 'handler', 'wake'] as const;
export type FailedKind = (typeof failedKinds)[number];

/** Our words for what failed and how. Fixed: nothing here comes from the failure. */
const kindWords: Readonly<Record<FailedKind, string>> = {
  script: 'the script',
  handler: 'an event handler',
  wake: 'a wake',
};
const classWords: Readonly<Record<ErrorClass, string>> = {
  type_errors: 'had type errors, so it did not run',
  no_main: 'had no main function to run',
  load_failed: 'could not be loaded',
  threw: 'threw while it ran',
  timed_out: 'was stopped at its time limit',
  crashed: 'ended without a result',
};

/** Our own words for a failure: e.g. "the script threw while it ran". */
export const ourMessage = (kind: FailedKind, errorClass: ErrorClass): string =>
  `${kindWords[kind]} ${classWords[errorClass]}`;

/** One failure, with ids and classes only. */
export type CapabilityFailed = {
  readonly kind: FailedKind;
  /**
   * What ran: `RunCapabilityScript` for any script (a script has no name of
   * its own, so a script's failures are told apart by class only); the
   * event's name for a handler or a wake.
   */
  readonly name: string;
  /** `own` for the agent's own code; the runtime's version for the package's. */
  readonly version: string;
  /** Where it failed: a script's failure class, or `handle` / `wake`. */
  readonly step: string;
  readonly errorClass: ErrorClass;
  /** Our words for it, from `ourMessage`. */
  readonly ourMessage: string;
  /** Its trace, to read with `telemetry.recent`, when it has one. */
  readonly traceId?: string;
  /** The failed span in that trace, so a diagnosis can be its child. */
  readonly spanId?: string;
  /** The wake it happened in, when it did. */
  readonly wakeId?: string;
  readonly at: string;
};

const isErrorClass = (text: string | undefined): text is ErrorClass =>
  errorClasses.some((known) => known === text);

/**
 * Why a script's run failed, as a class, or nothing when it didn't: its
 * process's own reason, else stopped at its time limit, else it ended
 * without saying (`crashed`).
 */
export const scriptFailure = (
  executed: Executed,
  stopped: boolean
): ErrorClass | undefined => {
  if (executed.kind === 'succeeded') return undefined;
  if (executed.reason !== undefined) return executed.reason;
  return stopped ? 'timed_out' : 'crashed';
};

/**
 * The W3C context of the span that failed, when it is known: a diagnosis
 * starts under it, so the failure and what came of it are one trace.
 */
export const failedTraceparent = (
  failed: Pick<CapabilityFailed, 'traceId' | 'spanId'>
): string | undefined =>
  failed.traceId === undefined || failed.spanId === undefined
    ? undefined
    : `00-${failed.traceId}-${failed.spanId}-01`;

/** The span of a script's run in the agent's process (`index.ts`). */
export const scriptSpan = 'agent.capability_script';
/** What a script's failure is named: the tool it ran through. */
export const scriptName = 'RunCapabilityScript';

/**
 * The failure a finished span records, if it records one: a script's run
 * that failed with a class we know. Anything else is no failure of ours.
 */
export const failureOf = (span: SpanRecord): CapabilityFailed | undefined => {
  if (span.name !== scriptSpan || span.status !== 'error') return undefined;
  if (!isErrorClass(span.errorClass)) return undefined;
  const wakeId = span.attributes[wakeIdAttribute];
  return {
    kind: 'script',
    name: scriptName,
    version: 'own',
    step: span.errorClass,
    errorClass: span.errorClass,
    ourMessage: ourMessage('script', span.errorClass),
    traceId: span.traceId,
    spanId: span.spanId,
    ...(typeof wakeId === 'string' ? { wakeId } : {}),
    at: span.start,
  };
};

/** A failed handler or wake, for the records: stopped at its time limit, or it threw. */
export const runFailure = ({
  kind,
  event,
  version,
  timedOut,
  at,
}: {
  readonly kind: 'handler' | 'wake';
  readonly event: string;
  readonly version: string;
  readonly timedOut: boolean;
  readonly at: Temporal.Instant;
}): CapabilityFailed => {
  const errorClass: ErrorClass = timedOut ? 'timed_out' : 'threw';
  return {
    kind,
    name: event,
    version,
    step: match(kind)
      .with('handler', () => 'handle')
      .with('wake', () => 'wake')
      .exhaustive(),
    errorClass,
    ourMessage: ourMessage(kind, errorClass),
    at: isoText(at),
  };
};

/** Why a failure didn't wake the agent. */
export const skipReasons = [
  /** It happened in a diagnosis. */
  'diagnosis',
  /** The wake it happened in ran a script that worked, after it. */
  'recovered',
  /** A failure of the same kind and class was diagnosed within the hour. */
  'recent',
  /** The day's diagnoses are spent. */
  'daily',
  /** The day's budget is mostly spent. */
  'budget',
] as const;
export type SkipReason = (typeof skipReasons)[number];

/** One line of the failure records. */
export const FailureLine = z.object({
  at: z.string(),
  kind: z.enum(failedKinds),
  name: z.string(),
  version: z.string(),
  step: z.string(),
  errorClass: z.enum(errorClasses),
  ourMessage: z.string(),
  traceId: z.string().optional(),
  wakeId: z.string().optional(),
  /** What came of it, on a second line: a diagnosis, or why there was none. */
  wake: z.enum(['diagnosed', 'skipped']).optional(),
  why: z.enum(skipReasons).optional(),
});
export type FailureLine = z.infer<typeof FailureLine>;

/** The area's directory in the memory bucket (committed). */
export const telemetryOwner = 'telemetry';
/**
 * The records' directory in it: a file a day, `<yyyy-mm-dd>.jsonl` by the
 * UTC date of each line, appended only, so folding old days into the
 * rollup removes whole files and never rewrites one being appended to.
 */
export const failuresDirectory = 'failures';
const extension = '.jsonl';

/** Where the failure records are: `state/memory/telemetry/failures`. */
export const failuresAt = (
  state: { readonly memory: (owner: string) => string },
  join: (...parts: readonly string[]) => string
): string => join(state.memory(telemetryOwner), failuresDirectory);

/** What came of a failure. */
export type Outcome =
  | { readonly wake: 'diagnosed' }
  | { readonly wake: 'skipped'; readonly why: SkipReason };

export type TelemetryRecords = {
  /** Adds the failure to its day's file. */
  readonly failure: (failed: CapabilityFailed) => Promise<void>;
  /**
   * Adds what came of it, decided at `at`: a line like its own, with the
   * outcome, in the day it was decided.
   */
  readonly decided: (
    failed: CapabilityFailed,
    outcome: Outcome,
    at: Temporal.Instant
  ) => Promise<void>;
  /** Every line so far, oldest day first; lines that don't parse are skipped. */
  readonly lines: () => Promise<readonly FailureLine[]>;
};

/** The records, in day files under `directory`. */
export const telemetryRecords = ({
  disk,
  join,
  directory,
}: {
  readonly disk: Pick<Disk, 'append' | 'read' | 'list'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
}): TelemetryRecords => {
  const append = (line: FailureLine) =>
    disk.append(
      join(directory, `${dayOf(line.at)}${extension}`),
      jsonLine(FailureLine.parse(line))
    );
  return {
    failure: append,
    decided: (failed, outcome, at) =>
      append({ ...failed, ...outcome, at: isoText(at) }),
    lines: async () =>
      (
        await Promise.all(
          (
            await disk.list(directory)
          )
            .filter((name) => name.endsWith(extension))
            .map(async (name) =>
              parseLines(FailureLine, await disk.read(join(directory, name)))
            )
        )
      ).flat(),
  };
};
