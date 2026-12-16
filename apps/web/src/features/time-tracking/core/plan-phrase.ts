import {
  instantAtWallClock,
  localWallClock,
} from '@core/natural-time/wall-clock';
import type {
  NaturalTimeError,
  NaturalTimeOutcome,
  NaturalTimeWasmModule,
} from '@core/natural-time/wasm-module';
import { addMonths } from 'date-fns';
import { MAX_ENTRY_MINUTES } from './parse-length';

type PhraseReader = Pick<NaturalTimeWasmModule, 'read' | 'readOtherMeridiem'>;

export const DEFAULT_PLAN_MINUTES = 60;
/** The server plans a session at most this far ahead. */
const LATEST_PLAN_MONTHS_AHEAD = 12;

/** What a planned span says about itself beyond its start and end. */
export type PlanNote =
  | 'amAssumed'
  | 'pmAssumed'
  | 'yearAssumed'
  | 'defaultLength';

export type PlanOption = {
  id: string;
  start: Date;
  end: Date;
  minutes: number;
  notes: PlanNote[];
};

export type PlanUnreadReason =
  /** natural_time's own reasons; any repeat is `repeating`. */
  | Exclude<NaturalTimeError, 'unsupportedRepeat'>
  /** A planned session happens once. */
  | 'repeating'
  /** A day with no time on it. */
  | 'noTime'
  /** A length or "in 2 hours" with no day or time. */
  | 'noStart'
  | 'tooLong'
  | 'tooFar'
  | 'passed'
  | 'skipped';

/** The spans a typed phrase plans, or why it plans none. */
/** What typed text offers to plan, or why it offers nothing. */
export type PlanChoices = {
  options: readonly PlanOption[];
  reason?: PlanUnreadReason | 'unavailable';
};

export type PlanPhraseReading =
  | { kind: 'read'; options: PlanOption[] }
  | { kind: 'unread'; reason: PlanUnreadReason };

/**
 * Reads `phrase` as a span of time to plan, at `now` in the browser's time
 * zone: "tue 2pm 1h", "tue 2-4pm", "fri 10am 90m". A start with no length
 * plans an hour. A guessed am or pm also offers the other half of the day,
 * after the guess, as Remind me does. A day with no time, a start relative to
 * now, a span longer than a day, one that has already ended and one past the
 * server's year ahead are never offered.
 */
export function readPlanPhrase(
  reader: PhraseReader,
  phrase: string,
  now: Date
): PlanPhraseReading {
  const wallClock = localWallClock(now);
  const guess = reader.read(phrase, wallClock, 'span');
  if (guess.outcome === 'unread') {
    const reason =
      guess.error === 'unsupportedRepeat' ? 'repeating' : guess.error;
    return { kind: 'unread', reason };
  }
  if (guess.repeat) return { kind: 'unread', reason: 'repeating' };
  if (guess.start.kind === 'day') return { kind: 'unread', reason: 'noTime' };
  if (guess.start.kind === 'after') {
    return { kind: 'unread', reason: 'noStart' };
  }

  const readings: NaturalTimeOutcome[] = [guess];
  if (guess.assumed.meridiem) {
    readings.push(reader.readOtherMeridiem(phrase, wallClock, 'span'));
  }

  const spans: Extract<Span, { kind: 'span' }>[] = [];
  let refusal: PlanUnreadReason | undefined;
  for (const reading of readings) {
    if (reading.outcome === 'unread') continue;
    const span = spanOf(reading, now);
    if (span.kind === 'refused') {
      refusal ??= span.reason;
      continue;
    }
    if (spans.some(({ start }) => start.getTime() === span.start.getTime())) {
      continue;
    }
    spans.push(span);
  }
  if (!spans.length) return { kind: 'unread', reason: refusal ?? 'passed' };

  const options = spans.map((span, index): PlanOption => {
    const notes: PlanNote[] = [];
    // Only the first span offered is the guess; the other half of the day
    // after it is the alternative.
    if (span.assumed.meridiem && index === 0) {
      notes.push(span.start.getHours() < 12 ? 'amAssumed' : 'pmAssumed');
    }
    if (span.assumed.year) notes.push('yearAssumed');
    if (span.defaultLength) notes.push('defaultLength');
    return {
      id: `plan-${span.start.getTime()}-${span.end.getTime()}`,
      start: span.start,
      end: span.end,
      minutes: span.minutes,
      notes,
    };
  });
  return { kind: 'read', options };
}

type Span =
  | {
      kind: 'span';
      start: Date;
      end: Date;
      minutes: number;
      defaultLength: boolean;
      assumed: { meridiem: boolean; year: boolean };
    }
  | { kind: 'refused'; reason: PlanUnreadReason };

/**
 * Why a span can't be planned: the server's limits, and a span already over;
 * nothing when it can.
 */
export function planSpanRefusal(
  start: Date,
  end: Date,
  now: Date
): PlanUnreadReason | undefined {
  const minutes = Math.round((end.getTime() - start.getTime()) / 60_000);
  if (minutes < 1) return 'endBeforeStart';
  if (minutes > MAX_ENTRY_MINUTES) return 'tooLong';
  if (end.getTime() <= now.getTime()) return 'passed';
  if (start > addMonths(now, LATEST_PLAN_MONTHS_AHEAD)) return 'tooFar';
  return undefined;
}

/** A span picked as fields: what it plans, or why it can't. */
export type PickedPlanSpan =
  | { kind: 'span'; start: Date; end: Date }
  | { kind: 'refused'; reason: PlanUnreadReason };

/**
 * The span a day (`YYYY-MM-DD`), a start time (`HH:mm`) and a length name, by
 * the same rules as a typed one.
 */
export function pickedPlanSpan(
  day: string,
  time: string,
  minutes: number,
  now: Date
): PickedPlanSpan {
  const start = instantAtWallClock(`${day}T${time}:00`);
  if (!start) return { kind: 'refused', reason: 'skipped' };
  const end = new Date(start.getTime() + minutes * 60_000);
  const refusal = planSpanRefusal(start, end, now);
  return refusal
    ? { kind: 'refused', reason: refusal }
    : { kind: 'span', start, end };
}

function spanOf(
  reading: Extract<NaturalTimeOutcome, { outcome: 'read' }>,
  now: Date
): Span {
  if (
    reading.start.kind !== 'at' ||
    (reading.end && reading.end.kind !== 'at')
  ) {
    return { kind: 'refused', reason: 'unrecognized' };
  }
  const start = instantAtWallClock(reading.start.local);
  if (!start) return { kind: 'refused', reason: 'skipped' };
  const end =
    reading.end?.kind === 'at'
      ? instantAtWallClock(reading.end.local)
      : new Date(start.getTime() + DEFAULT_PLAN_MINUTES * 60_000);
  if (!end) return { kind: 'refused', reason: 'skipped' };
  const minutes = Math.round((end.getTime() - start.getTime()) / 60_000);
  const refusal = planSpanRefusal(start, end, now);
  if (refusal) return { kind: 'refused', reason: refusal };
  return {
    kind: 'span',
    start,
    end,
    minutes,
    defaultLength: !reading.end,
    assumed: { meridiem: reading.assumed.meridiem, year: reading.assumed.year },
  };
}
