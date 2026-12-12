import { t } from '@app/lib/i18n';
import { TZDate } from '@date-fns/tz';
import { addDays, format, isMatch, parse, startOfDay } from 'date-fns';
import { match } from 'ts-pattern';

export const TASK_DUE_DATE_BUCKETS = [
  {
    id: 'overdue',
    get label() {
      return t('tasksView.overdue');
    },
  },
  {
    id: 'today',
    get label() {
      return t('viewMenus.startDateToday');
    },
  },
  {
    id: 'tomorrow',
    get label() {
      return t('viewMenus.startDateTomorrow');
    },
  },
  {
    id: 'next_7_days',
    get label() {
      return t('viewMenus.startDateNext7Days');
    },
  },
  {
    id: 'later',
    get label() {
      return t('viewMenus.startDateLater');
    },
  },
  {
    id: 'no_due_date',
    get label() {
      return t('tasksView.noDueDate');
    },
  },
] as const;

export type TaskDueDateBucket = (typeof TASK_DUE_DATE_BUCKETS)[number]['id'];
export type TaskDueDateFilter =
  | { type: TaskDueDateBucket | 'has_due_date' }
  | { type: 'range'; start?: string; end?: string };

/** Frozen viewer-local date-bucket boundaries shared by filtering and pagination. */
export type DateBucketBoundaries = {
  timeZone: string;
  today: string;
  boundaries: {
    today: string;
    tomorrow: string;
    day_two: string;
    day_eight: string;
  };
};

export type TaskDatePredicate =
  | { hasDate: boolean }
  | { dateRange: { start?: string; end?: string } };

export function createDateBucketBoundaries(
  now: Date,
  timeZone: string
): DateBucketBoundaries {
  const today = startOfDay(new TZDate(now, timeZone));
  const utc = (days: number) => new Date(addDays(today, days)).toISOString();
  return {
    timeZone,
    today: format(today, 'yyyy-MM-dd'),
    boundaries: {
      today: utc(0),
      tomorrow: utc(1),
      day_two: utc(2),
      day_eight: utc(8),
    },
  };
}

/** A picker day becomes midnight in the viewer's timezone, not midnight UTC. */
export function taskDateOnlyToIso(
  value: string,
  timeZone: string
): string | undefined {
  if (!isMatch(value, 'yyyy-MM-dd')) return;
  return new Date(
    parse(value, 'yyyy-MM-dd', new TZDate(0, timeZone))
  ).toISOString();
}

export function taskDueDatePredicate(
  filter: TaskDueDateFilter | undefined,
  calendar: DateBucketBoundaries
): TaskDatePredicate | undefined {
  if (!filter) return;
  const b = calendar.boundaries;
  return match(filter)
    .with({ type: 'has_due_date' }, () => ({ hasDate: true }))
    .with({ type: 'no_due_date' }, () => ({ hasDate: false }))
    .with({ type: 'overdue' }, () => ({ dateRange: { end: b.today } }))
    .with({ type: 'today' }, () => ({
      dateRange: { start: b.today, end: b.tomorrow },
    }))
    .with({ type: 'tomorrow' }, () => ({
      dateRange: { start: b.tomorrow, end: b.day_two },
    }))
    .with({ type: 'next_7_days' }, () => ({
      dateRange: { start: b.day_two, end: b.day_eight },
    }))
    .with({ type: 'later' }, () => ({ dateRange: { start: b.day_eight } }))
    .with({ type: 'range' }, ({ start, end }) => {
      const endDay = end && taskDateOnlyToIso(end, calendar.timeZone);
      return {
        dateRange: {
          ...(start && { start: taskDateOnlyToIso(start, calendar.timeZone) }),
          ...(endDay && {
            end: new Date(
              addDays(new TZDate(endDay, calendar.timeZone), 1)
            ).toISOString(),
          }),
        },
      };
    })
    .exhaustive();
}

export function taskMatchesDueDate(
  value: string | undefined,
  predicate: TaskDatePredicate | undefined
): boolean {
  if (!predicate) return true;
  const due = value ? Date.parse(value) : NaN;
  if ('hasDate' in predicate) return Number.isFinite(due) === predicate.hasDate;
  if (!Number.isFinite(due)) return false;
  const { start, end } = predicate.dateRange;
  return (
    (!start || due >= Date.parse(start)) && (!end || due < Date.parse(end))
  );
}

export function taskDueDateBucket(
  value: string | undefined,
  calendar: DateBucketBoundaries
): TaskDueDateBucket {
  if (!value || !Number.isFinite(Date.parse(value))) return 'no_due_date';
  const due = Date.parse(value);
  const b = calendar.boundaries;
  if (due < Date.parse(b.today)) return 'overdue';
  if (due < Date.parse(b.tomorrow)) return 'today';
  if (due < Date.parse(b.day_two)) return 'tomorrow';
  if (due < Date.parse(b.day_eight)) return 'next_7_days';
  return 'later';
}

/**
 * Presentation urgency for an open task, based on viewer-local calendar days.
 * A due date with a time of day is overdue from that moment, not from the
 * next day.
 */
export function taskDueDateUrgency(
  value: string | undefined,
  closed: boolean,
  calendar: DateBucketBoundaries,
  timed?: { now: number }
): 'danger' | 'warning' | undefined {
  if (closed || !value) return;
  const due = Date.parse(value);
  if (!Number.isFinite(due)) return;
  const b = calendar.boundaries;
  if (due < Date.parse(b.today)) return 'danger';
  if (timed && due < timed.now) return 'danger';
  if (due < Date.parse(b.day_two)) return 'warning';
}

/** Hide deadline columns that cannot contain a task matching the current filter. */
export function taskDueDateBucketMatchesFilter(
  bucket: TaskDueDateBucket,
  predicate: TaskDatePredicate | undefined,
  calendar: DateBucketBoundaries
): boolean {
  if (!predicate) return true;
  if ('hasDate' in predicate)
    return (bucket !== 'no_due_date') === predicate.hasDate;
  if (bucket === 'no_due_date') return false;
  const bounds = taskDueDatePredicate({ type: bucket }, calendar);
  if (!bounds || !('dateRange' in bounds)) return false;
  const start = (value?: string) => (value ? Date.parse(value) : -Infinity);
  const end = (value?: string) => (value ? Date.parse(value) : Infinity);
  return (
    start(bounds.dateRange.start) < end(predicate.dateRange.end) &&
    start(predicate.dateRange.start) < end(bounds.dateRange.end)
  );
}

/** Inclusive picker bounds for a broad deadline bucket. */
export function taskDueDatePickerBounds(
  bucket: TaskDueDateBucket,
  calendar: DateBucketBoundaries
): { min?: string; max?: string } {
  const day = (offset: number) =>
    format(
      addDays(new TZDate(calendar.boundaries.today, calendar.timeZone), offset),
      'yyyy-MM-dd'
    );
  return match(bucket)
    .with('overdue', () => ({ max: day(-1) }))
    .with('today', () => ({ min: day(0), max: day(0) }))
    .with('tomorrow', () => ({ min: day(1), max: day(1) }))
    .with('next_7_days', () => ({ min: day(2), max: day(7) }))
    .with('later', () => ({ min: day(8) }))
    .with('no_due_date', () => ({}))
    .exhaustive();
}

export function isTaskDueDateBucket(value: string): value is TaskDueDateBucket {
  return TASK_DUE_DATE_BUCKETS.some((bucket) => bucket.id === value);
}

/**
 * Start date buckets mirror the due date's; a start before today has started
 * rather than being overdue.
 */
export const TASK_START_DATE_BUCKETS = [
  {
    id: 'started',
    get label() {
      return t('viewMenus.startDateStarted');
    },
  },
  {
    id: 'today',
    get label() {
      return t('viewMenus.startDateToday');
    },
  },
  {
    id: 'tomorrow',
    get label() {
      return t('viewMenus.startDateTomorrow');
    },
  },
  {
    id: 'next_7_days',
    get label() {
      return t('viewMenus.startDateNext7Days');
    },
  },
  {
    id: 'later',
    get label() {
      return t('viewMenus.startDateLater');
    },
  },
  {
    id: 'no_start_date',
    get label() {
      return t('viewMenus.noStartDate');
    },
  },
] as const;

export type TaskStartDateBucket =
  (typeof TASK_START_DATE_BUCKETS)[number]['id'];
export type TaskStartDateFilter =
  | { type: TaskStartDateBucket | 'has_start_date' }
  | { type: 'range'; start?: string; end?: string };

function startAsDueBucket(bucket: TaskStartDateBucket): TaskDueDateBucket {
  return match(bucket)
    .with('started', () => 'overdue' as const)
    .with('no_start_date', () => 'no_due_date' as const)
    .with('today', 'tomorrow', 'next_7_days', 'later', (same) => same)
    .exhaustive();
}

function startAsDueFilter(filter: TaskStartDateFilter): TaskDueDateFilter {
  if (filter.type === 'range') return filter;
  if (filter.type === 'has_start_date') return { type: 'has_due_date' };
  return { type: startAsDueBucket(filter.type) };
}

export function taskStartDatePredicate(
  filter: TaskStartDateFilter | undefined,
  calendar: DateBucketBoundaries
): TaskDatePredicate | undefined {
  return taskDueDatePredicate(filter && startAsDueFilter(filter), calendar);
}

export function taskStartDateBucket(
  value: string | undefined,
  calendar: DateBucketBoundaries
): TaskStartDateBucket {
  return match(taskDueDateBucket(value, calendar))
    .with('overdue', () => 'started' as const)
    .with('no_due_date', () => 'no_start_date' as const)
    .with('today', 'tomorrow', 'next_7_days', 'later', (same) => same)
    .exhaustive();
}

export function taskStartDatePickerBounds(
  bucket: TaskStartDateBucket,
  calendar: DateBucketBoundaries
): { min?: string; max?: string } {
  return taskDueDatePickerBounds(startAsDueBucket(bucket), calendar);
}

export function isTaskStartDateBucket(
  value: string
): value is TaskStartDateBucket {
  return TASK_START_DATE_BUCKETS.some((bucket) => bucket.id === value);
}
