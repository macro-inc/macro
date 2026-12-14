/**
 * The flows log: one JSON line per run, repair, optimize pass, version change
 * and parking, in the `flows` stream (`state/log/.../flows.jsonl`). It is
 * what `flowLogs` and `flowHealth` read back, so its shape is parsed with
 * zod. Never an input, an output or a value: ids, outcomes, timings, and an
 * error's class and message with secrets masked.
 */
import { z } from 'zod';
import { maskSecrets } from '../../redaction/index.ts';
import { limits } from './config.ts';

/** How a run ended. */
export type RunOutcome =
  /** The script finished. */
  | 'ok'
  /** A dry run reached its first write and stopped there. */
  | 'dry-run'
  /** The script threw, or couldn't be loaded. */
  | 'failed'
  /** Signed out, and only a person can sign in again. */
  | 'needs-human'
  /** Refused before it started: a vault item it names can't be used. */
  | 'missing-credential';

export type RunEntry = {
  readonly kind: 'run';
  readonly flow: string;
  readonly version: number;
  readonly runId: string;
  readonly startedAt: string;
  readonly endedAt: string;
  readonly durationMs: number;
  readonly outcome: RunOutcome;
  readonly dryRun: boolean;
  /** Attempts after the first: one after signing in again. */
  readonly retries: number;
  /** Whether the run signed in again (a fresh cookie jar). */
  readonly reauth: boolean;
  readonly errorClass?: string;
  readonly errorMessage?: string;
  /** What a dry run stopped before. */
  readonly wouldDo?: string;
  /** The vault items it named that can't be used, by the flow's names for them. */
  readonly missing?: readonly string[];
  /** The repair this run tested, by the failing run it repaired. */
  readonly testing?: string;
  /** What it cost in model spend, when any (a flow run is no model call: 0). */
  readonly cost?: number;
};

export type RepairEntry = {
  readonly kind: 'repair';
  readonly flow: string;
  readonly from: number;
  readonly to: number;
  readonly failingRunId: string;
  /** The run that tested the new version. */
  readonly testRunId: string;
  readonly startedAt: string;
  readonly endedAt: string;
  readonly durationMs: number;
  /** `repaired`: the new version passed and runs now. `failed`: it didn't, and the old one stays. */
  readonly outcome: 'repaired' | 'failed';
  readonly errorClass?: string;
  readonly errorMessage?: string;
  readonly cost?: number;
};

export type OptimizeEntry = {
  readonly kind: 'optimize';
  readonly flow: string;
  readonly optimizeId: string;
  /** `started`: handed to a task of its own; `finished`: it saved a version. */
  readonly phase: 'started' | 'finished';
  readonly at: string;
  readonly taskId?: string;
  readonly version?: number;
  readonly durationMs?: number;
  readonly cost?: number;
};

export type VersionEntry = {
  readonly kind: 'version';
  readonly flow: string;
  readonly action: 'saved' | 'rollback';
  readonly at: string;
  readonly from?: number;
  readonly to: number;
};

export type ParkEntry = {
  readonly kind: 'parked';
  readonly flow: string;
  readonly version: number;
  readonly at: string;
  readonly reason: 'repairs-failed' | 'human-sign-in';
  readonly taskId?: string;
};

export type FlowLogEntry =
  | RunEntry
  | RepairEntry
  | OptimizeEntry
  | VersionEntry
  | ParkEntry;

const Outcome = z.enum([
  'ok',
  'dry-run',
  'failed',
  'needs-human',
  'missing-credential',
]);

const RunSchema: z.ZodType<RunEntry> = z.object({
  kind: z.literal('run'),
  flow: z.string(),
  version: z.number().int(),
  runId: z.string(),
  startedAt: z.string(),
  endedAt: z.string(),
  durationMs: z.number(),
  outcome: Outcome,
  dryRun: z.boolean(),
  retries: z.number().int(),
  reauth: z.boolean(),
  errorClass: z.string().optional(),
  errorMessage: z.string().optional(),
  wouldDo: z.string().optional(),
  missing: z.array(z.string()).optional(),
  testing: z.string().optional(),
  cost: z.number().optional(),
});

const RepairSchema: z.ZodType<RepairEntry> = z.object({
  kind: z.literal('repair'),
  flow: z.string(),
  from: z.number().int(),
  to: z.number().int(),
  failingRunId: z.string(),
  testRunId: z.string(),
  startedAt: z.string(),
  endedAt: z.string(),
  durationMs: z.number(),
  outcome: z.enum(['repaired', 'failed']),
  errorClass: z.string().optional(),
  errorMessage: z.string().optional(),
  cost: z.number().optional(),
});

const OptimizeSchema: z.ZodType<OptimizeEntry> = z.object({
  kind: z.literal('optimize'),
  flow: z.string(),
  optimizeId: z.string(),
  phase: z.enum(['started', 'finished']),
  at: z.string(),
  taskId: z.string().optional(),
  version: z.number().int().optional(),
  durationMs: z.number().optional(),
  cost: z.number().optional(),
});

const VersionSchema: z.ZodType<VersionEntry> = z.object({
  kind: z.literal('version'),
  flow: z.string(),
  action: z.enum(['saved', 'rollback']),
  at: z.string(),
  from: z.number().int().optional(),
  to: z.number().int(),
});

const ParkSchema: z.ZodType<ParkEntry> = z.object({
  kind: z.literal('parked'),
  flow: z.string(),
  version: z.number().int(),
  at: z.string(),
  reason: z.enum(['repairs-failed', 'human-sign-in']),
  taskId: z.string().optional(),
});

/** A line of the log read back; lines of any other shape are dropped. */
export const FlowLogLine: z.ZodType<FlowLogEntry> = z.union([
  RunSchema,
  RepairSchema,
  OptimizeSchema,
  VersionSchema,
  ParkSchema,
]);

/** When an entry happened, for ordering and windows. */
export const entryAt = (entry: FlowLogEntry): string =>
  entry.kind === 'run' || entry.kind === 'repair' ? entry.startedAt : entry.at;

/**
 * An error as the log keeps it: its class, and its message with secrets
 * masked (the values the run knows first, then known shapes) and cut.
 */
export const loggedError = (
  error: unknown,
  known: readonly string[] = []
): { readonly errorClass: string; readonly errorMessage: string } => {
  const errorClass = error instanceof Error ? error.name : typeof error;
  const text = error instanceof Error ? error.message : String(error);
  const masked = maskSecrets(text, {
    known: known.map((value) => ({ value })),
  }).value;
  return {
    errorClass,
    errorMessage:
      masked.length > limits.errorChars
        ? `${masked.slice(0, limits.errorChars)}…`
        : masked,
  };
};
