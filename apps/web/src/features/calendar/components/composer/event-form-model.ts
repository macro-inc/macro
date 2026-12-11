import {
  deviceTimeZone,
  isSameTimeZone,
} from '@app/features/calendar-time-zone/core/time-zone';
import { t } from '@app/lib/i18n';
import {
  type CombinedRecipientItem,
  recipientEntityMapper,
  type WithCustomUserInput,
} from '@core/user/combinedRecipient';
import { parseLocalDate } from '@core/util/local-date';
import { TZDateMini } from '@date-fns/tz';
import type { CalendarCapabilities } from '@service-calendar/generated/schemas/calendarCapabilities';
import type { CalendarProvider } from '@service-calendar/generated/schemas/calendarProvider';
import type { ConferenceChange } from '@service-calendar/generated/schemas/conferenceChange';
import type { EventTime } from '@service-calendar/generated/schemas/eventTime';
import type { OutOfOfficeProperties } from '@service-calendar/generated/schemas/outOfOfficeProperties';
import type { EventReminderOverride } from '@service-storage/generated/schemas/eventReminderOverride';
import type { EventReminders } from '@service-storage/generated/schemas/eventReminders';
import type { EventType } from '@service-storage/generated/schemas/eventType';
import type { GuestPolicy } from '@service-storage/generated/schemas/guestPolicy';
import {
  addDays,
  addHours,
  addMinutes,
  endOfDay,
  format,
  parseISO,
  startOfHour,
} from 'date-fns';
import { type Accessor, batch, createMemo, createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import {
  type CalendarCallChoice,
  getCalendarCall,
} from '../../core/calendar-call';
import {
  nextDraftStart,
  TIMED_DRAFT_MINUTES,
} from '../../core/composer-timing';
import { clockInstantIn } from '../../primitives/composer-time-zone';
import type { CalendarEvent, CalendarSource } from '../../types';
import { isTimedPointEvent } from '../../utils/calendar-date';
import {
  calendarGeneratedMacroCallUrl as calendarMacroCallUrl,
  removeCalendarMacroCall,
} from '../../utils/macro-call-link';
import {
  buildRecurrenceLines,
  defaultCustomConfig,
  describeRecurrenceConfig,
  describeRecurrenceLinesInZone,
  formatRecurrenceDescription,
  isValidRecurrenceConfig,
  parseRecurrenceConfig,
  type RecurrenceConfig,
  type RecurrenceZone,
  recurrenceConfigForForm,
  recurrenceConfigsEqual,
  recurrenceConfigToStore,
  recurrencePresetsInZone,
  recurrenceZoneName,
  WEEKDAY_CODES,
  type WeekdayCode,
} from '../../utils/recurrence';
import type { EventEditorOutOfOffice } from './out-of-office';

/** `<input type="date">` value. */
const DATE_VALUE = 'yyyy-MM-dd';
/** `<input type="datetime-local">` value. */
const DATETIME_VALUE = "yyyy-MM-dd'T'HH:mm";

/**
 * A clock time as the moment it names in `timeZone`, the device's when that
 * is omitted or is the device's own; `undefined` when it names none.
 */
function clockInstant(value: string, timeZone: string | undefined) {
  if (timeZone && !isSameTimeZone(timeZone, deviceTimeZone() ?? '')) {
    return clockInstantIn(value, timeZone);
  }
  const instant = new Date(value);
  return Number.isNaN(instant.getTime()) ? undefined : instant;
}

/** Shared feedback for incomplete or unparseable composer dates. */
export function eventDateValidationError(
  state: Pick<EventEditorInitialValues, 'allDay' | 'start' | 'end'>
): string | undefined {
  for (const endpoint of ['start', 'end'] as const) {
    const value = state[endpoint];
    if (!value)
      return endpoint === 'start'
        ? t('calendar.enterStartDate')
        : t('calendar.enterEndDate');
    const valid = state.allDay
      ? parseLocalDate(value) !== undefined
      : !Number.isNaN(new Date(value).getTime());
    if (!valid)
      return endpoint === 'start'
        ? t('calendar.enterValidStartDate')
        : t('calendar.enterValidEndDate');
  }
  return undefined;
}
/** A date or time control of the composer's range. */
export type EventRangeField = `${'start' | 'end'}-${'date' | 'time'}`;

/** Why a range can't be saved; `skipped-zone-time` names no single control. */
export type DateRangeIssue =
  | 'end-date-before-start'
  | 'end-time-before-start'
  | 'skipped-zone-time';

/**
 * The one control a range problem is about: an entry that is missing or not
 * a date, else the end of a range that ends before it starts (its date when
 * it falls on an earlier day or the event is all day).
 */
export function eventRangeErrorField(
  state: Pick<EventEditorInitialValues, 'allDay' | 'start' | 'end'>,
  endsTooEarly: boolean
): EventRangeField | undefined {
  const kind = state.allDay ? 'date' : 'time';
  for (const endpoint of ['start', 'end'] as const) {
    const value = state[endpoint];
    const valid =
      !!value &&
      (state.allDay
        ? parseLocalDate(value) !== undefined
        : !Number.isNaN(new Date(value).getTime()));
    if (!valid) return `${endpoint}-${kind}`;
  }
  if (!endsTooEarly) return undefined;
  return state.allDay || state.end.slice(0, 10) < state.start.slice(0, 10)
    ? 'end-date'
    : 'end-time';
}
const isDateOnly = (value: string) => parseLocalDate(value) !== undefined;

/** Option displayed by an event editor recurrence selector. */
export interface EventEditorRecurrenceOption {
  value: string;
  label: string;
}

function shiftDateValue(value: string, days: number) {
  return format(addDays(parseISO(value), days), DATE_VALUE);
}

/** Local midnight of a `yyyy-MM-dd` date, as a UTC ISO instant. */
function localMidnightIso(date: string): string {
  return new Date(`${date}T00:00`).toISOString();
}

/** Default editor slot: the next full hour, one hour long. */
function defaultEditorTimes(reference: Date) {
  const start = addHours(startOfHour(reference), 1);
  return { start, end: addHours(start, 1) };
}

/** Conferencing displayed by the editor before it is submitted. */
export type EventEditorConferenceChoice = CalendarCallChoice;

/** Values used to initialize the shared event editor form. */
export interface EventEditorInitialValues {
  title: string;
  allDay: boolean;
  /** `datetime-local` value, or `date` value in all-day mode. */
  start: string;
  /** Inclusive end shown to the user; all-day submissions add the exclusive day. */
  end: string;
  /** Exact provider instant, preserved only for an unchanged imported point. */
  importedPointTime?: Extract<EventTime, { kind: 'timed' }>;
  recurrenceLines: string[];
  calendarId?: string;
  guests: string;
  location: string;
  description: string;
  /** What conferencing the saved event should carry. */
  conference: EventEditorConferenceChoice;
  /** Per-user reminder configuration; absent means the calendar default. */
  reminders?: EventReminders;
  /** Provider event type of the edited event; absent for new events. */
  eventType?: EventType;
  /**
   * Out-of-office decline behavior. Absent while the event is not out of
   * office, and on an edited out-of-office event until the user picks decline
   * settings — the provider readback does not expose the stored ones.
   */
  outOfOffice?: EventEditorOutOfOffice;
  /** Event type of the copy `reminders` belong to. Absent for new events. */
  reminderEventType?: EventType;
  /** What guests may do; absent means Google's defaults. */
  guestPolicy?: GuestPolicy;
}

/** Calendar option displayed by the event editor. */
export interface EventEditorCalendarOption {
  provider?: CalendarProvider;
  capabilities?: CalendarCapabilities;
  id: string;
  /** Connected account identifier, shared by calendars in the same account. */
  accountId?: string;
  label: string;
  name?: string;
  accountLabel?: string;
  color: string;
  /** Resolved source including the account's color preferences. */
  source?: CalendarSource;
  /** Provider defaults shown until the event's reminders are customized. */
  defaultReminders?: EventReminderOverride[];
  /** Whether this is its account's primary calendar, the only kind Google
   * accepts out-of-office events on. */
  isPrimary?: boolean;
}

/** Editable fields that a create/edit owner may disable. */
type EventEditorField =
  | 'title'
  | 'allDay'
  | 'start'
  | 'end'
  | 'recurrence'
  | 'calendar'
  | 'guests'
  | 'location'
  | 'description'
  | 'conference'
  | 'reminders'
  | 'outOfOffice';

/** Field-level disabled state supplied by a create/edit owner. */
export type EventEditorDisabledFields = Partial<
  Record<EventEditorField, boolean>
>;

/** Validated values emitted by the shared event editor form. */
export interface EventEditorSubmitValues {
  title: string;
  time: EventTime;
  recurrenceLines?: string[];
  calendarId?: string;
  guestEmails: string[];
  location: string;
  description: string;
  /** Selected conferencing, including client-managed Macro call links. */
  conferenceChoice: EventEditorConferenceChoice;
  /** Present only when provider conferencing should change. */
  conference?: ConferenceChange;
  /** Present only when the user changed the event's reminder configuration. */
  reminders?: EventReminders;
  /**
   * Present when the save is out of office: on create its presence marks the
   * event as out of office, on edit it patches the decline behavior of an
   * event that already is.
   */
  outOfOffice?: OutOfOfficeProperties;
  /** Present only when the user changed what guests may do. */
  guestPolicy?: GuestPolicy;
}

export function defaultEditorInitialValues(
  reference = new Date(),
  _macroCallsEnabled = false
): EventEditorInitialValues {
  const { start, end } = defaultEditorTimes(reference);
  return {
    title: '',
    allDay: false,
    start: format(start, DATETIME_VALUE),
    end: format(end, DATETIME_VALUE),
    recurrenceLines: [],
    calendarId: undefined,
    guests: '',
    location: '',
    description: '',
    conference: 'none',
    reminders: undefined,
    eventType: undefined,
    outOfOffice: undefined,
  };
}

/** Converts a FullCalendar-style selected range into create-event values. */
export function calendarSelectionToEditorInitialValues(
  selection: {
    start: Date;
    end: Date;
    allDay: boolean;
  },
  macroCallsEnabled = false
): EventEditorInitialValues {
  const initialValues = defaultEditorInitialValues(
    selection.start,
    macroCallsEnabled
  );
  if (selection.allDay) {
    return {
      ...initialValues,
      allDay: true,
      start: format(selection.start, DATE_VALUE),
      end: format(addDays(selection.end, -1), DATE_VALUE),
    };
  }

  return {
    ...initialValues,
    start: format(selection.start, DATETIME_VALUE),
    end: format(selection.end, DATETIME_VALUE),
  };
}

function initialConferenceChoice(
  event: CalendarEvent
): EventEditorConferenceChoice {
  return getCalendarCall(event)?.kind ?? 'none';
}

/**
 * Guest emails an existing event seeds into the editor: every attendee except
 * the viewer when they are a mere guest. The organizer is kept even when it is
 * the viewer, so a replacement attendee list submitted by the organizer never
 * drops them. So is the viewer's own row on an event they organize through a
 * calendar Google names as the organizer, such as their secondary calendar,
 * which lists them only as a guest.
 */
export function eventGuestEmails(event: CalendarEvent): string[] {
  return event.attendees
    .filter(
      (attendee) =>
        attendee.isOrganizer || !attendee.isSelf || event.viewerCan.organize
    )
    .map((attendee) => attendee.email);
}

/** Converts an existing event into values for the shared editor. */
export function calendarEventToEditorInitialValues(
  event: CalendarEvent
): EventEditorInitialValues {
  const guests = eventGuestEmails(event).join(', ');
  const content = removeCalendarMacroCall(event, calendarMacroCallUrl(event));

  if (event.allDay) {
    const start = isDateOnly(event.start)
      ? event.start
      : format(new Date(event.start), DATE_VALUE);
    const exclusiveEnd = isDateOnly(event.end)
      ? event.end
      : format(new Date(event.end), DATE_VALUE);
    return {
      title: event.title,
      allDay: true,
      start,
      end: shiftDateValue(exclusiveEnd, -1),
      recurrenceLines: [...event.recurrenceLines],
      calendarId: event.calendarId ?? event.calendar.id,
      guests,
      location: content.location,
      description: content.description,
      conference: initialConferenceChoice(event),
      reminders: event.reminders,
      eventType: event.eventType,
      reminderEventType: event.reminderEventType,
      guestPolicy: event.guestPolicy,
    };
  }

  return {
    title: event.title,
    allDay: false,
    start: format(new Date(event.start), DATETIME_VALUE),
    end: format(new Date(event.end), DATETIME_VALUE),
    importedPointTime: isTimedPointEvent(event)
      ? {
          kind: 'timed',
          startsAt: event.start,
          endsAt: event.end,
          timeZone: event.timeZone ?? null,
        }
      : undefined,
    recurrenceLines: [...event.recurrenceLines],
    calendarId: event.calendarId ?? event.calendar.id,
    guests,
    location: content.location,
    description: content.description,
    conference: initialConferenceChoice(event),
    reminders: event.reminders,
    eventType: event.eventType,
    reminderEventType: event.reminderEventType,
    guestPolicy: event.guestPolicy,
  };
}

export function buildEventTime(
  state: EventEditorInitialValues,
  timeZone?: string
): EventTime | undefined {
  if (state.allDay) {
    if (eventDateValidationError(state) || state.end < state.start) {
      return undefined;
    }
    // Google has no date-based out-of-office event, so encode an all-day one as
    // a timed span covering whole days in the editor's time zone. It then reads
    // and renders as a full-day timed block, the same as Google Calendar shows
    // its own all-day out-of-office events.
    if (state.eventType === 'out_of_office') {
      return {
        kind: 'timed',
        startsAt: localMidnightIso(state.start),
        endsAt: localMidnightIso(shiftDateValue(state.end, 1)),
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
      };
    }
    return {
      kind: 'allDay',
      startDate: state.start,
      endDate: shiftDateValue(state.end, 1),
    };
  }

  const start = clockInstant(state.start, timeZone);
  const end = clockInstant(state.end, timeZone);
  if (!start || !end || end <= start) return undefined;
  return {
    kind: 'timed',
    startsAt: start.toISOString(),
    endsAt: end.toISOString(),
    timeZone: timeZone ?? Intl.DateTimeFormat().resolvedOptions().timeZone,
  };
}

/** Copy shown when guests would be invited to an event that already ended. */
export function pastEventGuestsWarning() {
  return t('calendar.pastEventGuestsWarning');
}

/**
 * When the edited range ends, its clock read in `timeZone` (the device's when
 * omitted), or `undefined` while the range does not parse.
 */
export function eventEndsAt(
  state: EventEditorInitialValues,
  timeZone?: string
): Date | undefined {
  if (state.allDay) {
    const end = parseLocalDate(state.end);
    return end ? endOfDay(end) : undefined;
  }
  return clockInstant(state.end, timeZone);
}

/** Whether the edited range finished before `now`. In-progress events do not. */
export function eventHasEnded(
  state: EventEditorInitialValues,
  now = new Date(),
  timeZone?: string
) {
  const endsAt = eventEndsAt(state, timeZone);
  return endsAt !== undefined && endsAt.getTime() < now.getTime();
}

function parseGuestEmails(value: string) {
  return [...new Set(value.split(/[\s,;]+/).filter((email) => email !== ''))];
}

type EventEditorGuestKind = 'user' | 'contact';
export type EventEditorGuestOption =
  CombinedRecipientItem<EventEditorGuestKind>;
export type SelectedEventEditorGuest =
  WithCustomUserInput<EventEditorGuestKind>;

export function guestEmail(option: SelectedEventEditorGuest) {
  return option.data.email;
}

const LINE_BREAK_RUN = /\s*[\n\v\f\r\u0085\u2028\u2029]\s*/g;

/** Turns each run of spaces that holds a line break into one space. */
export function lineBreaksToSpaces(text: string): string {
  return text.replace(LINE_BREAK_RUN, ' ');
}

/**
 * An event title is one line: a line break inside it becomes a space, and one
 * at either end goes, with the spaces around it.
 */
export function singleLineTitle(title: string): string {
  return title.replace(LINE_BREAK_RUN, (run, offset: number) =>
    offset === 0 || offset + run.length === title.length ? '' : ' '
  );
}

export function initialGuestOptions(
  value: string,
  options: EventEditorGuestOption[]
): SelectedEventEditorGuest[] {
  return parseGuestEmails(value).map((email) => {
    const existing = options.find(
      (option) => guestEmail(option).toLowerCase() === email.toLowerCase()
    );
    return (
      existing ??
      recipientEntityMapper('custom')({
        id: `macro|${email}`,
        email,
        invalid: false,
      })
    );
  });
}

/** Both editor times switch representation when all-day toggles. */
export function convertTimesForAllDay(
  state: EventEditorInitialValues,
  allDay: boolean,
  previousTimes?: Pick<EventEditorInitialValues, 'start' | 'end'>,
  reference = new Date()
) {
  if (allDay === state.allDay) return state;
  if (allDay) {
    return {
      ...state,
      allDay,
      start: state.start.slice(0, 10),
      end: state.end.slice(0, 10),
    };
  }
  const nextHalfHour = nextDraftStart(reference);
  const startTime =
    previousTimes?.start.slice(11) || format(nextHalfHour, 'HH:mm');
  const endTime =
    previousTimes?.end.slice(11) ||
    format(addMinutes(nextHalfHour, TIMED_DRAFT_MINUTES), 'HH:mm');
  const start = `${state.start.slice(0, 10)}T${startTime}`;
  let end = `${state.end.slice(0, 10)}T${endTime}`;
  if (
    !previousTimes &&
    state.start.slice(0, 10) === state.end.slice(0, 10) &&
    parseISO(end) <= parseISO(start)
  ) {
    end = format(addDays(parseISO(end), 1), DATETIME_VALUE);
  }
  return { ...state, allDay, start, end };
}

export interface CreateEventEditorStateOptions {
  initialValues: EventEditorInitialValues;
  state: Accessor<EventEditorInitialValues>;
  recurrenceTimeZone?: string;
  /**
   * The form's clock times are written in `recurrenceTimeZone`, so a rule's
   * weekday is read from them as they are; otherwise they are the device's
   * and are moved into that zone first. The rule's end date is in
   * `recurrenceTimeZone` either way.
   */
  clockInRecurrenceTimeZone?: boolean;
  /**
   * The zone the form's clock times are in, the device's when it gives none.
   * A rule the form builds ends on a day in it, unless `recurrenceTimeZone`
   * names another.
   */
  clockTimeZone?: Accessor<string | undefined>;
  /**
   * An edited event's own zone, where its rule counts its days, with the day
   * shift to the form's clock in `clockTimeZone`; undefined once a save would
   * move the event to another zone. While a save keeps the event's time, and
   * so its zone, the form words and edits the rule in its clock's days, as
   * event details do, and stores it in the event's.
   */
  recurrenceZone?: (
    clockTimeZone: string | undefined
  ) => RecurrenceZone | undefined;
  isEdit?: boolean;
}

/** When the event starts, in the zone its recurrence is expressed in. */
function recurrenceStartOf(
  values: Pick<EventEditorInitialValues, 'allDay' | 'start'>,
  timeZone?: string
) {
  const parsed = values.allDay
    ? parseISO(values.start)
    : new Date(values.start);
  if (Number.isNaN(parsed.getTime())) return undefined;
  return !values.allDay && timeZone ? TZDateMini.tz(timeZone, parsed) : parsed;
}

/**
 * The editable form of the event's rule, read at `startsAt`, a date in the
 * zone the rule counts its days in. A weekly rule without BYDAY repeats on
 * the start's weekday (RFC 5545), so that weekday is spelled out, as the
 * weekly preset and the custom editor's day chips show it. `timeZone` is the
 * rule's, for its end date.
 */
function recurrenceConfigFor(
  values: EventEditorInitialValues,
  timeZone: string | undefined,
  startsAt: Date | undefined
) {
  if (values.recurrenceLines.length === 0) return undefined;
  const config = parseRecurrenceConfig(values.recurrenceLines, timeZone);
  if (config?.frequency !== 'WEEKLY' || config.byDay.length > 0) return config;
  if (!startsAt) return config;
  return {
    ...config,
    byDay: [WEEKDAY_CODES[startsAt.getDay()] as WeekdayCode],
  };
}

/** Shared recurrence and validation state used by event editor layouts. */
export function createEventEditorState(options: CreateEventEditorStateOptions) {
  const [initialValues, setInitialValues] = createSignal(options.initialValues);
  const startTimeZone = options.clockInRecurrenceTimeZone
    ? undefined
    : options.recurrenceTimeZone;
  // A save that moves the event's time writes it in the form's zone, and an
  // all-day rule's days are dates, the same in every zone.
  const keepsEventTime = (values: EventEditorInitialValues) => {
    const initial = initialValues();
    return (
      !values.allDay &&
      !initial.allDay &&
      values.start === initial.start &&
      values.end === initial.end
    );
  };
  const zoneFor = (values: EventEditorInitialValues) =>
    keepsEventTime(values)
      ? options.recurrenceZone?.(options.clockTimeZone?.())
      : undefined;
  const zone = () => zoneFor(options.state());
  /** The start the form's days are read from: the reader's. */
  const readerStartOf = (values: EventEditorInitialValues) =>
    recurrenceStartOf(values, startTimeZone) ?? new Date();
  const startInstantOf = (values: EventEditorInitialValues) =>
    clockInstant(values.start, options.clockTimeZone?.()) ??
    readerStartOf(values);
  /** The same start in the zone the stored rule counts its days in. */
  const eventStartOf = (values: EventEditorInitialValues) => {
    const timeZone = zoneFor(values)?.timeZone;
    return timeZone
      ? TZDateMini.tz(timeZone, startInstantOf(values))
      : readerStartOf(values);
  };
  const zoneNameFor = (values: EventEditorInitialValues) => {
    const timeZone = zoneFor(values)?.timeZone;
    return timeZone ? recurrenceZoneName(timeZone, startInstantOf(values)) : '';
  };
  const presetsFor = (values: EventEditorInitialValues) =>
    recurrencePresetsInZone(
      readerStartOf(values),
      eventStartOf(values),
      zoneFor(values),
      zoneNameFor(values)
    );
  /** The stored rule's config at `start`, in its own days. */
  const storedConfigFor = (
    values: EventEditorInitialValues,
    start: EventEditorInitialValues
  ) =>
    recurrenceConfigFor(
      values,
      options.recurrenceTimeZone,
      recurrenceStartOf(start, startTimeZone) && eventStartOf(start)
    );
  /** The stored rule's config at `start`, in the form's days. */
  const formConfigFor = (
    values: EventEditorInitialValues,
    start: EventEditorInitialValues
  ) => {
    const config = storedConfigFor(values, start);
    return config && recurrenceConfigForForm(config, zoneFor(start));
  };
  const recurrenceChoiceFor = (values: EventEditorInitialValues) => {
    if (values.recurrenceLines.length === 0) return 'none';
    const config = formConfigFor(values, values);
    if (!config) return 'existing';
    const preset = presetsFor(values).find((candidate) =>
      recurrenceConfigsEqual(candidate.config, config)
    );
    return preset?.id ?? 'custom';
  };
  const initialConfig = createMemo(() =>
    formConfigFor(initialValues(), initialValues())
  );
  const hasUnrepresentableRule = () =>
    initialValues().recurrenceLines.length > 0 && !initialConfig();

  // A rule whose days can't follow the reader's is edited in its own zone's.
  const startForRecurrence = createMemo(() =>
    zone()?.shift === null
      ? eventStartOf(options.state())
      : readerStartOf(options.state())
  );
  const presets = createMemo(() => presetsFor(options.state()));
  const describeRecurrence = (config: RecurrenceConfig) =>
    describeRecurrenceConfig(config, {
      allDay: options.state().allDay,
      start: readerStartOf(options.state()),
      eventStart: eventStartOf(options.state()),
      zone: zone(),
      zoneName: zoneNameFor(options.state()),
    });
  const [recurrenceChoice, setRecurrenceChoice] = createSignal(
    recurrenceChoiceFor(options.initialValues)
  );
  const recurrenceOptions = createMemo<EventEditorRecurrenceOption[]>(() => {
    const values = [
      { value: 'none', label: t('calendar.repeatNone') },
      ...presets().map((preset) => ({
        value: preset.id,
        label: preset.label,
      })),
    ];
    if (hasUnrepresentableRule()) {
      const lines = initialValues().recurrenceLines;
      const shown = zone();
      const rule = shown
        ? describeRecurrenceLinesInZone(lines, shown)
        : formatRecurrenceDescription(lines);
      values.push({
        value: 'existing',
        label: rule
          ? t('calendar.repeatExisting', { rule })
          : t('calendar.repeatExistingUnknown'),
      });
    }
    values.push({
      value: 'custom',
      label: t('calendar.repeatCustom'),
    });
    return values;
  });
  const selectedRecurrenceOption = () =>
    recurrenceOptions().find((option) => option.value === recurrenceChoice()) ??
    recurrenceOptions()[0];
  const [customConfig, setCustomConfig] = createSignal<RecurrenceConfig>(
    initialConfig() ?? defaultCustomConfig(startForRecurrence())
  );
  const changeRecurrenceChoice = (choice: string) => {
    if (choice === 'custom') {
      const seed =
        presets().find((preset) => preset.id === recurrenceChoice())?.config ??
        initialConfig() ??
        defaultCustomConfig(startForRecurrence());
      setCustomConfig(seed);
    }
    setRecurrenceChoice(choice);
  };
  const customValid = () =>
    recurrenceChoice() !== 'custom' || isValidRecurrenceConfig(customConfig());
  const recurrenceConfig = (): RecurrenceConfig | undefined => {
    const choice = recurrenceChoice();
    if (choice === 'none') return undefined;
    if (choice === 'existing') return initialConfig();
    return choice === 'custom'
      ? customConfig()
      : presets().find((candidate) => candidate.id === choice)?.config;
  };
  const recurrenceLines = (): string[] | undefined => {
    const choice = recurrenceChoice();
    if (choice === 'existing') return undefined;
    if (choice === 'none') return [];
    const config = recurrenceConfig();
    if (!config) return undefined;
    const stored = recurrenceConfigToStore(config, zone());
    // What the stored rule means at the current start: a weekly rule without
    // BYDAY follows the start to another weekday.
    const originalConfig = storedConfigFor(initialValues(), options.state());
    if (
      originalConfig &&
      options.state().allDay === initialValues().allDay &&
      recurrenceConfigsEqual(stored, originalConfig)
    ) {
      // Rebuilding an untouched rule can reorder fields, drop provider details
      // like WKST, or change UNTIL precision. Preserve it so a private reminder
      // edit does not accidentally request an organizer-only series update.
      return initialValues().recurrenceLines;
    }
    return buildRecurrenceLines(
      stored,
      options.state().allDay,
      options.recurrenceTimeZone ?? options.clockTimeZone?.()
    );
  };
  const unchangedImportedPoint = () => {
    const initial = initialValues();
    const current = options.state();
    return options.isEdit === true &&
      initial.importedPointTime !== undefined &&
      !current.allDay &&
      current.start === initial.start &&
      current.end === initial.end
      ? initial.importedPointTime
      : undefined;
  };
  const dateRangeIssue = createMemo((): DateRangeIssue | undefined => {
    const current = options.state();
    if (!current.start || !current.end) return undefined;
    if (current.allDay)
      return current.end < current.start ? 'end-date-before-start' : undefined;
    if (eventDateValidationError(current)) return undefined;
    const timeZone = options.clockTimeZone?.();
    const start = clockInstant(current.start, timeZone);
    const end = clockInstant(current.end, timeZone);
    // Only another zone than the device's leaves a well-formed time naming no
    // moment: one its daylight-saving change skips.
    if (!start || !end) return 'skipped-zone-time';
    return end <= start && !unchangedImportedPoint()
      ? 'end-time-before-start'
      : undefined;
  });
  const dateRangeError = () => {
    const issue = dateRangeIssue();
    if (!issue) return undefined;
    return match(issue)
      .with('end-date-before-start', () => t('calendar.endDateBeforeStart'))
      .with('end-time-before-start', () => t('calendar.endTimeBeforeStart'))
      .with('skipped-zone-time', () => t('calendar.invalidTimeZoneRange'))
      .exhaustive();
  };
  const eventTime = createMemo(
    () =>
      buildEventTime(options.state(), options.clockTimeZone?.()) ??
      unchangedImportedPoint()
  );
  const canSave = () => eventTime() !== undefined && customValid();
  const replaceInitialValues = (next: EventEditorInitialValues) => {
    batch(() => {
      setInitialValues(() => next);
      setRecurrenceChoice(recurrenceChoiceFor(next));
      setCustomConfig(
        formConfigFor(next, next) ?? defaultCustomConfig(startForRecurrence())
      );
    });
  };

  return {
    startForRecurrence,
    presets,
    describeRecurrence,
    recurrenceChoice,
    recurrenceOptions,
    selectedRecurrenceOption,
    customConfig,
    setCustomConfig,
    changeRecurrenceChoice,
    recurrenceLines,
    recurrenceConfig,
    dateRangeError,
    dateRangeIssue,
    eventTime,
    canSave,
    replaceInitialValues,
  };
}
