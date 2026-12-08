import { formatLocale, inEnglish, t } from '@app/lib/i18n';
import type { EventReminderOverride } from '@service-storage/generated/schemas/eventReminderOverride';
import type { EventReminders } from '@service-storage/generated/schemas/eventReminders';
import type { EventType } from '@service-storage/generated/schemas/eventType';
import { daysInWeek, minutesInDay, minutesInHour } from 'date-fns/constants';

/** The reminder method that fires Macro notifications. */
export const REMINDER_METHOD_POPUP = 'popup';

/** Google caps an event at five reminders. */
export const REMINDER_OVERRIDES_MAX = 5;

const minutesInWeek = minutesInDay * daysInWeek;

/** Offsets offered by the picker, matching Google Calendar's presets. */
export const REMINDER_PRESET_MINUTES = [
  0,
  5,
  10,
  15,
  30,
  minutesInHour,
  minutesInDay,
  minutesInWeek,
];

/** Parse the inline custom reminder without accepting fractional or unsafe offsets. */
export function customReminderMinutes(
  amount: string,
  unit: 'minutes' | 'hours' | 'days'
): number | undefined {
  if (amount.trim() === '') return undefined;
  const value = Number(amount);
  const multiplier = { minutes: 1, hours: minutesInHour, days: minutesInDay }[
    unit
  ];
  const minutes = value * multiplier;
  return Number.isSafeInteger(value) &&
    value >= 0 &&
    Number.isSafeInteger(minutes)
    ? minutes
    : undefined;
}

/** A translated label for a single reminder offset. */
export function formatReminderOffset(minutes: number): string {
  if (minutes === 0) return t('calendar.reminderAtStart');
  if (minutes % minutesInWeek === 0)
    return t('calendar.reminderWeeksBefore', {
      count: minutes / minutesInWeek,
    });
  if (minutes % minutesInDay === 0)
    return t('calendar.reminderDaysBefore', {
      count: minutes / minutesInDay,
    });
  if (minutes % minutesInHour === 0)
    return t('calendar.reminderHoursBefore', {
      count: minutes / minutesInHour,
    });
  return t('calendar.reminderMinutesBefore', { count: minutes });
}

/** An offset's amount alone ("10 min"), for a list that says "before" once. */
function formatReminderAmount(minutes: number): string {
  if (minutes % minutesInWeek === 0)
    return t('calendar.reminderWeeksShort', { count: minutes / minutesInWeek });
  if (minutes % minutesInDay === 0)
    return t('calendar.reminderDaysShort', { count: minutes / minutesInDay });
  if (minutes % minutesInHour === 0)
    return t('calendar.reminderHoursShort', { count: minutes / minutesInHour });
  return t('calendar.reminderMinutesShort', { count: minutes });
}

/** Several offsets with one "before": "10 min, 1 day before". */
export function formatReminderList(minutes: readonly number[]): string {
  // A list of separate reminders ("10分、1日前"), never one combined
  // duration, which the `unit` type would read it as.
  const list = new Intl.ListFormat(formatLocale(), {
    type: 'conjunction',
    style: 'narrow',
  });
  const before = minutes.filter((offset) => offset > 0);
  return list.format([
    ...(minutes.includes(0) ? [t('calendar.reminderAtStart')] : []),
    ...(before.length > 0
      ? [
          t('calendar.remindersBefore', {
            offsets: list.format(before.map(formatReminderAmount)),
          }),
        ]
      : []),
  ]);
}

/** The same label in English, for the event forms not translated yet. */
export function formatReminderOffsetInEnglish(minutes: number): string {
  return inEnglish(() => formatReminderOffset(minutes));
}

/** The popup offsets in a reminder list, sorted ascending. */
export function popupMinutes(
  overrides: EventReminderOverride[] | undefined
): number[] {
  return (overrides ?? [])
    .filter((reminder) => reminder.method === REMINDER_METHOD_POPUP)
    .map((reminder) => reminder.minutes)
    .sort((a, b) => a - b);
}

/**
 * Status-style events never resolve the calendar's default reminders:
 * Google's clients offer no notification setting on them and never notify.
 * Explicit overrides still apply on every type.
 */
const EVENT_TYPES_WITHOUT_DEFAULT_REMINDERS: ReadonlySet<EventType> = new Set([
  'working_location',
  'out_of_office',
  'focus_time',
  'birthday',
]);

/**
 * The reminders an event resolves to: its own overrides when it departed
 * from the calendar defaults, the calendar defaults otherwise. `undefined`
 * defaults means the calendar is unknown, which resolves to nothing rather
 * than guessing. Status-style events (working location, out of office,
 * focus time, birthdays) resolve the defaults to nothing, matching Google.
 */
export function resolveReminderOverrides(
  reminders: EventReminders | undefined,
  calendarDefaults: EventReminderOverride[] | undefined,
  eventType?: EventType
): EventReminderOverride[] {
  if (reminders && !reminders.useDefault) return reminders.overrides ?? [];
  if (eventType && EVENT_TYPES_WITHOUT_DEFAULT_REMINDERS.has(eventType)) {
    return [];
  }
  return calendarDefaults ?? [];
}

/**
 * Build the explicit reminder configuration a save submits after the user
 * edited the popup offsets. Non-popup overrides the event already carried
 * are preserved; an event that followed its calendar defaults stops doing
 * so, exactly like editing the pre-filled rows in Google Calendar.
 */
export function buildReminderOverrides(
  popupOffsets: number[],
  previous: EventReminders | undefined
): EventReminders {
  const preserved = (
    previous && !previous.useDefault ? (previous.overrides ?? []) : []
  ).filter((reminder) => reminder.method !== REMINDER_METHOD_POPUP);
  return {
    useDefault: false,
    overrides: [
      ...popupOffsets.map((minutes) => ({
        method: REMINDER_METHOD_POPUP,
        minutes,
      })),
      ...preserved,
    ],
  };
}
