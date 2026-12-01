import { formatLocale, t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import type { CallStatus, HistoryRecord, HistorySkip } from '../core/history';
import {
  failurePoint,
  type OutputValue,
  type RunAction,
  runActions,
} from '../core/run-summary';
import {
  type RunDayName,
  type RunOutcome,
  runOutcome,
} from '../core/step-history';

/** A duration as people read it: `120 ms`, `1.8 s`, `12 s`, `2 min 5 s`. */
export function formatDuration(ms: number): string {
  if (ms < 1000) return t('routineRuns.durationMs', { value: Math.round(ms) });
  if (ms < 60_000) {
    const value = ms / 1000;
    return t('routineRuns.durationS', {
      value: value < 10 ? Math.round(value * 10) / 10 : Math.round(value),
    });
  }
  const total = Math.round(ms / 1000);
  return t('routineRuns.durationMin', {
    minutes: Math.floor(total / 60),
    seconds: total % 60,
  });
}

/** How long a run took, when it has finished. */
export function runDuration(record: HistoryRecord): number | undefined {
  if (!record.startedAt || !record.endedAt) return undefined;
  const took = Date.parse(record.endedAt) - Date.parse(record.startedAt);
  return Number.isFinite(took) && took >= 0 ? took : undefined;
}

function validDate(iso: string | null | undefined): Date | undefined {
  if (!iso) return undefined;
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? undefined : date;
}

/** The time of day a run started, e.g. "9:14 AM". */
export function runTime(record: HistoryRecord): string | undefined {
  const date = validDate(record.startedAt);
  return date?.toLocaleTimeString(formatLocale(), {
    hour: 'numeric',
    minute: '2-digit',
  });
}

/** When a run started: "Today at 9:14 AM", or with its date, "Nov 28, 2026, 9:14 AM". */
export function runDateTime(
  record: HistoryRecord,
  now = new Date()
): string | undefined {
  const date = validDate(record.startedAt);
  if (!date) return undefined;
  const time = runTime(record) ?? '';
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (date.toDateString() === now.toDateString())
    return t('routineRuns.todayAt', { time });
  if (date.toDateString() === yesterday.toDateString())
    return t('routineRuns.yesterdayAt', { time });
  return new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(date);
}

export function dayLabel(day: RunDayName): string {
  return match(day)
    .with({ kind: 'today' }, () => t('routineRuns.today'))
    .with({ kind: 'yesterday' }, () => t('routineRuns.yesterday'))
    .with({ kind: 'date' }, ({ date, withYear }) =>
      new Intl.DateTimeFormat(formatLocale(), {
        weekday: 'short',
        month: 'short',
        day: 'numeric',
        ...(withYear ? { year: 'numeric' } : {}),
      }).format(date)
    )
    .exhaustive();
}

export function outcomeText(outcome: RunOutcome): string {
  return match(outcome)
    .with('running', () => t('routineRuns.outcomeRunning'))
    .with('succeeded', () => t('routineRuns.outcomeActed'))
    .with('failed', () => t('routineRuns.outcomeFailed'))
    .with('stopped', () => t('routineRuns.outcomeStopped'))
    .with('skipped', () => t('routineRuns.outcomeSkipped'))
    .with('nothing', () => t('routineRuns.outcomeNothing'))
    .exhaustive();
}

/** Why a condition kept a run from starting, in a line. */
export function skipText(skip: HistorySkip): string {
  return skip.reason === 'not_met'
    ? `${t('routineRuns.conditionNotMet')} · ${t('routineRuns.likelyYes', {
        percent: Math.round(skip.probability * 100),
      })}`
    : t('routineRuns.conditionUnavailable');
}

/** Why a condition kept a run from starting, as the run's explanation. */
export function skipBody(skip: HistorySkip): string {
  return match(skip)
    .with({ reason: 'not_met' }, ({ probability }) =>
      t('routineRuns.skippedNotMet', { percent: Math.round(probability * 100) })
    )
    .with({ reason: 'unavailable' }, () => t('routineRuns.skippedUnavailable'))
    .exhaustive();
}

export function callStatusText(status: CallStatus): string {
  return match(status)
    .with('completed', () => t('routineRuns.callStatusCompleted'))
    .with('failed', () => t('routineRuns.callStatusFailed'))
    .with('skipped', () => t('routineRuns.callStatusSkipped'))
    .with('refused', () => t('routineRuns.callStatusRefused'))
    .with('unknown', () => t('routineRuns.callStatusUnknown'))
    .exhaustive();
}

/** What became of a call that didn't go through, as the end of a sentence. */
export function callFailureText(status: CallStatus): string {
  return match(status)
    .with('refused', () => t('routineRuns.callFailureRefused'))
    .with('unknown', () => t('routineRuns.callFailureUnknown'))
    .with('failed', 'completed', 'skipped', () =>
      t('routineRuns.callFailureFailed')
    )
    .exhaustive();
}

/** A label with how many times it happened, when more than once: "Get message ×12". */
export function countedLabel(label: string, count: number): string {
  return count > 1 ? t('routineRuns.actionCount', { label, count }) : label;
}

/** One thing a run did, in a few words. */
export function actionText(action: RunAction): string {
  return match(action)
    .with({ kind: 'write' }, ({ label, count }) => countedLabel(label, count))
    .with({ kind: 'askedAi' }, () => t('routineRuns.askedAi'))
    .with({ kind: 'created' }, ({ routine }) =>
      t('routineRuns.createdRoutine', { name: routine.name })
    )
    .exhaustive();
}

/** Several short phrases as one, the way the interface language lists them. */
export function listText(parts: readonly string[]): string {
  return new Intl.ListFormat(formatLocale(), {
    style: 'short',
    type: 'unit',
  }).format(parts);
}

/** "30 calls · 2 writes, 28 reads", or "2 reads" when every call was one kind. */
export function callsText(tally: {
  calls: number;
  writes: number;
  reads: number;
}): string {
  if (tally.calls > 0 && tally.reads === tally.calls)
    return t('routineRuns.reads', { count: tally.reads });
  if (tally.calls > 0 && tally.writes === tally.calls)
    return t('routineRuns.writes', { count: tally.writes });
  return `${t('routineRuns.calls', { count: tally.calls })} · ${listText([
    t('routineRuns.writes', { count: tally.writes }),
    t('routineRuns.reads', { count: tally.reads }),
  ])}`;
}

export function outputValueText(value: OutputValue): string {
  return match(value)
    .with({ kind: 'text' }, ({ text }) => text)
    .with({ kind: 'number' }, ({ value }) =>
      new Intl.NumberFormat(formatLocale()).format(value)
    )
    .with({ kind: 'boolean' }, ({ value }) =>
      value ? t('routineRuns.yes') : t('routineRuns.no')
    )
    .with({ kind: 'none' }, () => t('routineRuns.none'))
    .with({ kind: 'list' }, ({ count }) => t('routineRuns.items', { count }))
    .with({ kind: 'record' }, ({ count }) => t('routineRuns.fields', { count }))
    .exhaustive();
}

/** A run's second line in the list: what it did, or why it didn't. */
export function runSummaryLine(record: HistoryRecord): {
  text: string;
  failure: boolean;
} {
  return match(runOutcome(record))
    .with('running', () => ({ text: t('routineRuns.running'), failure: false }))
    .with('skipped', () => ({
      text: record.skipped ? skipText(record.skipped) : '',
      failure: false,
    }))
    .with('stopped', () => ({ text: t('routineRuns.stopped'), failure: false }))
    .with('failed', () => ({
      text:
        failurePoint(record)?.step.error ??
        record.error ??
        t('routineRuns.runFailed'),
      failure: true,
    }))
    .with('nothing', () => ({
      text: t('routineRuns.changedNothing'),
      failure: false,
    }))
    .with('succeeded', () => {
      const actions = runActions(record);
      return {
        text: actions.length
          ? listText(actions.map(actionText))
          : t('routineRuns.ran'),
        failure: false,
      };
    })
    .exhaustive();
}
