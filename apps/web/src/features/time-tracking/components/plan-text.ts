import { formatLocale, t } from '@app/lib/i18n';
import { differenceInCalendarDays } from 'date-fns';
import { match } from 'ts-pattern';
import { formatLength } from '../core/format-length';
import { MAX_ENTRY_MINUTES } from '../core/parse-length';
import type { PlanNote, PlanUnreadReason } from '../core/plan-phrase';
import type { TimeWriteError } from '../queries/write-result';

/** A planned span as people read it: `Tue, Dec 8, 2:00 – 3:00 PM`. */
export function formatPlanSpan(start: Date, end: Date): string {
  return new Intl.DateTimeFormat(formatLocale(), {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
  }).formatRange(start, end);
}

/**
 * When a planned session starts, short enough for a pill: `Fri 10 AM` within
 * the coming week, `Dec 21, 10 AM` after it.
 */
export function formatNextPlan(start: Date, now: Date): string {
  const days = differenceInCalendarDays(start, now);
  return new Intl.DateTimeFormat(formatLocale(), {
    ...(days >= 0 && days < 7
      ? { weekday: 'short' }
      : { month: 'short', day: 'numeric' }),
    hour: 'numeric',
    ...(start.getMinutes() ? { minute: '2-digit' } : {}),
  }).format(start);
}

/** A planned span with its length and anything guessed about it. */
export function planSpanDetail(
  start: Date,
  end: Date,
  minutes: number,
  notes: readonly PlanNote[] = []
): string {
  return [
    t('timeTracking.planSpan', {
      span: formatPlanSpan(start, end),
      length: formatLength(minutes),
    }),
    ...notes.map(planNoteText),
  ].join(' · ');
}

export function planNoteText(note: PlanNote): string {
  return match(note)
    .with('amAssumed', () => t('timeTracking.planAmAssumed'))
    .with('pmAssumed', () => t('timeTracking.planPmAssumed'))
    .with('yearAssumed', () => t('timeTracking.planYearAssumed'))
    .with('defaultLength', () => t('timeTracking.planDefaultLength'))
    .exhaustive();
}

/** Why typed text plans nothing, or that typed times can't be read now. */
export function planReasonText(
  reason: PlanUnreadReason | 'unavailable'
): string {
  return match(reason)
    .with('noTime', () => t('timeTracking.planNoTime'))
    .with('noStart', () => t('timeTracking.planNoStart'))
    .with('tooLong', () =>
      t('timeTracking.planTooLong', { hours: MAX_ENTRY_MINUTES / 60 })
    )
    .with('tooFar', () => t('timeTracking.planTooFar'))
    .with('passed', () => t('timeTracking.planPassed'))
    .with('skipped', () => t('timeTracking.planSkipped'))
    .with('unavailable', () => t('timeTracking.planUnavailable'))
    .with('unrecognized', () => t('timeTracking.planUnrecognized'))
    .with('repeating', () => t('timeTracking.planRepeating'))
    .with('conflict', () => t('timeTracking.planConflict'))
    .with('invalidDate', () => t('timeTracking.planInvalidDate'))
    .with('invalidTime', () => t('timeTracking.planInvalidTime'))
    .with('weekdayMismatch', () => t('timeTracking.planWeekdayMismatch'))
    .with('durationWithoutTime', () =>
      t('timeTracking.planDurationWithoutTime')
    )
    .with('endBeforeStart', () => t('timeTracking.planEndBeforeStart'))
    .with('outOfRange', () => t('timeTracking.planOutOfRange'))
    .exhaustive();
}

/** Why a plan did not land, as the place it was typed says it. */
export function planErrorText(error: TimeWriteError): string {
  return error.kind === 'refused' && error.code === 'FORBIDDEN'
    ? t('timeTracking.planNotAllowed')
    : t('timeTracking.planFailed');
}
