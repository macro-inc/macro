/**
 * When a failure wakes the agent to find out why: a short, cheap wake,
 * rate-limited, counted in the day's budget, never for a diagnosis's own
 * failure, and never when the wake it happened in went on to recover. Its
 * request is our fixed words and the failure's typed fields only.
 */
import type { SpanRecord } from '@macro-inc/muppet/utilities/telemetry';
import { instant } from '@macro-inc/muppet/utilities/time';
import { wakeIdAttribute, wakeSpan } from '../../agent/wake.ts';
import { fill } from '../../prompt/fill.ts';
import diagnosisText from './diagnosis.md' with { type: 'text' };
import noTraceText from './diagnosis-no-trace.md' with { type: 'text' };
import traceText from './diagnosis-trace.md' with { type: 'text' };
import {
  type CapabilityFailed,
  type FailureLine,
  type SkipReason,
  scriptSpan,
} from './failures.ts';

/** The event a diagnosis wake is for: the failures source's name. */
export const diagnosisEvent = 'capabilityFailures';

/** The spec's numbers (Q2). */
export const diagnosisLimits = {
  /**
   * At most one diagnosis per (name, class) in this long. Every script is
   * named `RunCapabilityScript`, so for scripts this is one per class.
   */
  sameFailureEvery: Temporal.Duration.from({ hours: 1 }),
  /** At most this many a day. */
  perDay: 6,
  /** What one may spend, and how many turns it may take. */
  budgetUsd: 0.5,
  maxTurns: 8,
  timeoutMs: 10 * 60_000,
  /** None once the day has spent this share of its cap. */
  spentShare: 0.8,
} as const;

export type Decision =
  | { readonly kind: 'go' }
  | { readonly kind: 'skip'; readonly why: SkipReason };

const same = (line: FailureLine, failed: CapabilityFailed): boolean =>
  line.name === failed.name && line.errorClass === failed.errorClass;

/** The limits every wake the agent starts by itself keeps: a diagnosis, a stuck check. */
export type SelfWakeLimits = {
  /** At most one of the same kind in this long. */
  readonly sameEvery: Temporal.Duration;
  /** At most this many a day. */
  readonly perDay: number;
  /** None once the day has spent this share of its cap. */
  readonly spentShare: number;
};

/** Why the limits held a self-started wake back. */
export type Held = 'recent' | 'daily' | 'budget';

/**
 * The one guard on wakes the agent starts by itself: `same` are when wakes
 * of the same kind were decided, `all` when any of this kind of wake was,
 * `spent` what today's runs cost, `dayBegan` when the owner's today began.
 */
export const withinLimits = ({
  limits,
  same,
  all,
  now,
  dayBegan,
  spent,
  perDayUsd,
}: {
  readonly limits: SelfWakeLimits;
  readonly same: readonly Temporal.Instant[];
  readonly all: readonly Temporal.Instant[];
  readonly now: Temporal.Instant;
  readonly dayBegan: Temporal.Instant;
  readonly spent: number;
  readonly perDayUsd: number;
}): { readonly kind: 'go' } | { readonly kind: 'skip'; readonly why: Held } => {
  const since = (at: Temporal.Instant, from: Temporal.Instant) =>
    Temporal.Instant.compare(at, from) >= 0;
  const recentFrom = now.subtract(limits.sameEvery);
  if (same.some((at) => since(at, recentFrom)))
    return { kind: 'skip', why: 'recent' };
  if (all.filter((at) => since(at, dayBegan)).length >= limits.perDay)
    return { kind: 'skip', why: 'daily' };
  if (spent >= perDayUsd * limits.spentShare)
    return { kind: 'skip', why: 'budget' };
  return { kind: 'go' };
};

/**
 * Whether the limits let this failure wake the agent now: `lines` are the
 * records so far (a diagnosis's line is dated when it was decided), `spent`
 * what today's runs cost, `dayBegan` when the owner's today began.
 */
export const decide = ({
  failed,
  lines,
  now,
  dayBegan,
  spent,
  perDayUsd,
}: {
  readonly failed: CapabilityFailed;
  readonly lines: readonly FailureLine[];
  readonly now: Temporal.Instant;
  readonly dayBegan: Temporal.Instant;
  readonly spent: number;
  readonly perDayUsd: number;
}): Decision => {
  const diagnosed = lines.filter((line) => line.wake === 'diagnosed');
  return withinLimits({
    limits: {
      sameEvery: diagnosisLimits.sameFailureEvery,
      perDay: diagnosisLimits.perDay,
      spentShare: diagnosisLimits.spentShare,
    },
    same: diagnosed
      .filter((line) => same(line, failed))
      .map((line) => instant(line.at)),
    all: diagnosed.map((line) => instant(line.at)),
    now,
    dayBegan,
    spent,
    perDayUsd,
  });
};

const inWake = (span: SpanRecord, wakeId: string): boolean =>
  span.attributes[wakeIdAttribute] === wakeId;

/** Whether this span is the end of the wake `wakeId`. */
export const endsWake = (span: SpanRecord, wakeId: string): boolean =>
  span.name === wakeSpan && inWake(span, wakeId);

/**
 * Whether this span is a script that worked in the failure's wake, after
 * the failure: then that wake recovered, and there is nothing to diagnose.
 */
export const recovers = (span: SpanRecord, failed: CapabilityFailed): boolean =>
  failed.wakeId !== undefined &&
  span.name === scriptSpan &&
  span.status !== 'error' &&
  inWake(span, failed.wakeId) &&
  Temporal.Instant.compare(instant(span.start), instant(failed.at)) > 0;

/** The request: only our fixed words and the failure's typed fields. */
export const diagnosisRequest = (failed: CapabilityFailed): string =>
  fill(diagnosisText, {
    kind: failed.kind,
    name: failed.name,
    version: failed.version,
    step: failed.step,
    message: failed.ourMessage,
    trace:
      failed.traceId === undefined
        ? fill(noTraceText)
        : fill(traceText, { traceId: failed.traceId }),
  });
