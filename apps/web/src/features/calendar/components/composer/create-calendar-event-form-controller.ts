import {
  moveAllDayRange,
  moveTimedRange,
} from '@app/components/date-time-range/time-range';
import { t } from '@app/lib/i18n';
import type { OutOfOfficeProperties } from '@service-calendar/generated/schemas/outOfOfficeProperties';
import type { GuestPolicy } from '@service-storage/generated/schemas/guestPolicy';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createSignal,
  on,
  untrack,
} from 'solid-js';
import {
  availableCalendarCalls,
  type CalendarCallChoice,
} from '../../core/calendar-call';
import { conferenceForAccount } from '../../core/call-preference';
import { DEFAULT_GUEST_POLICY } from '../../types';
import {
  buildReminderOverrides,
  popupMinutes,
  REMINDER_METHOD_POPUP,
  REMINDER_OVERRIDES_MAX,
  resolveReminderOverrides,
} from '../../utils/event-reminders';
import {
  parseRecurrenceConfig,
  recurrenceConfigsEqual,
} from '../../utils/recurrence';
import {
  type CreateEventEditorStateOptions,
  convertTimesForAllDay,
  createEventEditorState,
  type EventEditorCalendarOption,
  type EventEditorConferenceChoice,
  type EventEditorGuestOption,
  type EventEditorInitialValues,
  type EventEditorSubmitValues,
  eventHasEnded,
  guestEmail,
  initialGuestOptions,
  pastEventGuestsWarning,
  type SelectedEventEditorGuest,
  singleLineTitle,
} from './event-form-model';
import {
  type EventEditorEventKind,
  type EventEditorOutOfOffice,
  eventKindOf,
} from './out-of-office';

interface EventComposerFormSnapshot {
  title: string;
  allDay: boolean;
  start: string;
  end: string;
  recurrenceLines: readonly string[];
  calendarId?: string;
  guestEmails: readonly string[];
  location: string;
  description: string;
  conference: EventEditorConferenceChoice;
  reminderMinutes: readonly number[];
  eventKind: EventEditorEventKind;
  autoDeclineMode?: EventEditorOutOfOffice['autoDeclineMode'];
  declineMessage: string;
  guestPolicy: GuestPolicy;
}

function guestPolicyOf(values: EventEditorInitialValues): GuestPolicy {
  return values.guestPolicy ?? DEFAULT_GUEST_POLICY;
}

function guestPoliciesEqual(first: GuestPolicy, second: GuestPolicy) {
  return (
    first.canModify === second.canModify &&
    first.canInviteOthers === second.canInviteOthers &&
    first.canSeeOtherGuests === second.canSeeOtherGuests
  );
}

function normalizedGuestEmails(emails: readonly string[]) {
  return emails.map((email) => email.trim().toLowerCase()).sort();
}

function arraysEqual<Value>(first: readonly Value[], second: readonly Value[]) {
  return (
    first.length === second.length &&
    first.every((value, index) => value === second[index])
  );
}

function recurrenceLinesEqual(
  first: readonly string[],
  second: readonly string[]
) {
  if (arraysEqual(first, second)) return true;

  const firstConfig = parseRecurrenceConfig([...first]);
  const secondConfig = parseRecurrenceConfig([...second]);
  return (
    firstConfig !== undefined &&
    secondConfig !== undefined &&
    recurrenceConfigsEqual(firstConfig, secondConfig)
  );
}

function isEventComposerFormDirty(
  initial: EventComposerFormSnapshot,
  current: EventComposerFormSnapshot
) {
  return (
    initial.title !== current.title ||
    initial.allDay !== current.allDay ||
    initial.start !== current.start ||
    initial.end !== current.end ||
    initial.calendarId !== current.calendarId ||
    initial.location !== current.location ||
    initial.description !== current.description ||
    initial.conference !== current.conference ||
    initial.eventKind !== current.eventKind ||
    initial.autoDeclineMode !== current.autoDeclineMode ||
    initial.declineMessage !== current.declineMessage ||
    !guestPoliciesEqual(initial.guestPolicy, current.guestPolicy) ||
    !arraysEqual(
      normalizedGuestEmails(initial.guestEmails),
      normalizedGuestEmails(current.guestEmails)
    ) ||
    !recurrenceLinesEqual(initial.recurrenceLines, current.recurrenceLines) ||
    !arraysEqual(initial.reminderMinutes, current.reminderMinutes)
  );
}

export interface CreateCalendarEventFormControllerOptions {
  initialValue: EventEditorInitialValues;
  /** Editing a saved event, whose initial guests already hold an invitation. */
  isEdit?: boolean;
  calendarOptions: Accessor<EventEditorCalendarOption[]>;
  /** Override the default account; undefined means wait for it or choose explicitly. */
  defaultCalendarId?: Accessor<string | undefined>;
  /** Scoped initial guest metadata; the open picker owns personal suggestions. */
  guestOptions: Accessor<EventEditorGuestOption[]>;
  recurrenceTimeZone?: string;
  /** See `CreateEventEditorStateOptions.clockInRecurrenceTimeZone`. */
  clockInRecurrenceTimeZone?: boolean;
  /** See `CreateEventEditorStateOptions.clockTimeZone`. */
  clockTimeZone?: Accessor<string | undefined>;
  /** See `CreateEventEditorStateOptions.recurrenceZone`. */
  recurrenceZone?: CreateEventEditorStateOptions['recurrenceZone'];
  onChange?: (value: EventEditorInitialValues) => void;
  /** Only automatically generated creation defaults can be reconciled with late capabilities. */
  conferenceIsDefault?: boolean;
  macroCallsEnabled?: Accessor<boolean>;
  conferencePreference?: {
    value: (accountId: string | undefined) => CalendarCallChoice | undefined;
    remember: (
      accountId: string | undefined,
      choice: CalendarCallChoice
    ) => void;
  };
}

function cloneValue(value: EventEditorInitialValues): EventEditorInitialValues {
  return {
    ...value,
    recurrenceLines: [...value.recurrenceLines],
    reminders: value.reminders
      ? {
          ...value.reminders,
          overrides: value.reminders.overrides?.map((reminder) => ({
            ...reminder,
          })),
        }
      : undefined,
    outOfOffice: value.outOfOffice ? { ...value.outOfOffice } : undefined,
    guestPolicy: value.guestPolicy ? { ...value.guestPolicy } : undefined,
  };
}

function sameEditorFields(
  current: EventEditorInitialValues,
  next: EventEditorInitialValues
) {
  const fields = new Set([
    ...Object.keys(current),
    ...Object.keys(next),
  ]) as Set<keyof EventEditorInitialValues>;
  return [...fields].every((field) => Object.is(current[field], next[field]));
}

function normalizedReminderMinutes(minutes: readonly number[]) {
  return [...new Set(minutes)].sort((first, second) => first - second);
}

/** Caller-owned state and commands for the reusable calendar event form. */
export function createCalendarEventFormController(
  options: CreateCalendarEventFormControllerOptions
) {
  const [initialValue, setInitialValue] = createSignal(
    cloneValue(options.initialValue)
  );
  const [state, setState] = createSignal(cloneValue(options.initialValue));
  let previousTimedRange = options.initialValue.allDay
    ? undefined
    : { start: options.initialValue.start, end: options.initialValue.end };
  let conferenceDefaultPhase: 'initial' | 'settled' | 'calendar' | 'explicit' =
    options.conferenceIsDefault === true && options.isEdit !== true
      ? 'initial'
      : 'explicit';
  const [conferenceHasChoice, setConferenceHasChoice] = createSignal(
    conferenceDefaultPhase === 'explicit' ||
      options.initialValue.conference !== 'none'
  );
  // Invalidate per-edit picker intent when loaded details replace the draft.
  const [detailsRevision, setDetailsRevision] = createSignal(0);

  const [initialGuests, setInitialGuests] = createSignal(
    initialGuestOptions(options.initialValue.guests, options.guestOptions())
  );
  const initialGuestEmails = () => initialGuests().map(guestEmail);

  const [selectedGuests, setSelectedGuestsState] = createSignal<
    SelectedEventEditorGuest[]
  >(initialGuests());

  const recurrence = createEventEditorState({
    initialValues: options.initialValue,
    state,
    recurrenceTimeZone: options.recurrenceTimeZone,
    clockInRecurrenceTimeZone: options.clockInRecurrenceTimeZone,
    clockTimeZone: options.clockTimeZone,
    recurrenceZone: options.recurrenceZone,
    isEdit: options.isEdit,
  });

  const isOutOfOffice = () => state().eventType === 'out_of_office';
  const eventKind = () => eventKindOf(state().eventType);

  // Google only accepts out-of-office events on primary calendars, so the
  // picker offers nothing else while creating one — unless no primary is
  // writable, where the full list stays and the backend explains the refusal.
  // An edited event's calendar cannot change, so its single option stays.
  const primaryCalendarOptions = createMemo(() =>
    options.calendarOptions().filter((option) => option.isPrimary === true)
  );
  const restrictsCalendars = () =>
    isOutOfOffice() &&
    options.isEdit !== true &&
    primaryCalendarOptions().length > 0;
  const availableCalendarOptions = () =>
    restrictsCalendars() ? primaryCalendarOptions() : options.calendarOptions();

  const defaultCalendarId = () =>
    options.defaultCalendarId
      ? options.defaultCalendarId()
      : availableCalendarOptions()[0]?.id;
  const effectiveCalendarId = () => {
    const chosen = state().calendarId;
    if (!restrictsCalendars()) {
      return chosen ?? defaultCalendarId();
    }
    // The restriction also steers a selection made before it applied.
    const available = availableCalendarOptions();
    return (
      available.find((option) => option.id === chosen)?.id ??
      defaultCalendarId()
    );
  };

  const calendarOptionFor = (calendarId: string | undefined) =>
    options
      .calendarOptions()
      .find((option) => option.id === (calendarId ?? defaultCalendarId()));

  const selectedCalendarOption = () => calendarOptionFor(effectiveCalendarId());

  createEffect(
    on(selectedCalendarOption, (calendar) => {
      if (!calendar?.capabilities) return;
      if (
        conferenceDefaultPhase !== 'initial' &&
        conferenceDefaultPhase !== 'calendar'
      )
        return;
      const initial = conferenceDefaultPhase === 'initial';
      conferenceDefaultPhase = 'settled';
      const current = untrack(state).conference;
      const remembered = options.conferencePreference?.value(
        calendar.accountId
      );
      const conference = conferenceForAccount({
        current,
        available: availableCalendarCalls(
          options.macroCallsEnabled?.() ?? true,
          calendar.capabilities.conferenceProvider
        ),
        remembered,
        initial,
      });
      batch(() => {
        if (initial) setConferenceHasChoice(remembered === conference);
        if (initial) setInitialValue((value) => ({ ...value, conference }));
        setState((value) => ({ ...value, conference }));
      });
      options.onChange?.(untrack(value));
    })
  );

  // Reminder defaults come from the calendar a save would actually target,
  // which the out-of-office restriction may have steered away from the
  // stated `calendarId`.
  const resolvedReminderMinutesFor = (values: EventEditorInitialValues) =>
    normalizedReminderMinutes(
      popupMinutes(
        resolveReminderOverrides(
          values.reminders,
          calendarOptionFor(values.calendarId ?? effectiveCalendarId())
            ?.defaultReminders,
          values.reminderEventType ?? values.eventType
        )
      )
    );
  const baselineReminderMinutes = () => resolvedReminderMinutesFor(state());
  const initialReminderMinutes = () =>
    resolvedReminderMinutesFor(initialValue());
  const [reminderEdits, setReminderEdits] = createSignal<
    number[] | undefined
  >();
  const reminderMinutes = createMemo(
    () => reminderEdits() ?? baselineReminderMinutes()
  );
  const preservedReminderCount = createMemo(() => {
    const reminders = state().reminders;
    if (!reminders || reminders.useDefault) return 0;
    return (reminders.overrides ?? []).filter(
      (reminder) => reminder.method !== REMINDER_METHOD_POPUP
    ).length;
  });
  const canAddReminder = () =>
    reminderMinutes().length + preservedReminderCount() <
    REMINDER_OVERRIDES_MAX;
  const reminderUpdate = () => {
    const edits = reminderEdits();
    if (
      edits === undefined ||
      arraysEqual(
        normalizedReminderMinutes(edits),
        normalizedReminderMinutes(baselineReminderMinutes())
      )
    ) {
      return undefined;
    }
    return buildReminderOverrides(edits, state().reminders);
  };

  const effectiveRecurrenceLines = () =>
    recurrence.recurrenceLines() ?? initialValue().recurrenceLines;

  const value = createMemo<EventEditorInitialValues>(() => {
    const reminders = reminderUpdate();
    return {
      ...state(),
      recurrenceLines: [...effectiveRecurrenceLines()],
      guests: selectedGuests().map(guestEmail).join(', '),
      reminders: reminders ?? state().reminders,
    };
  });

  // A new out-of-office event hides guests, location, and conferencing, so a
  // create blanks them — a value lingering from before a kind switch is
  // neither dirty nor saved. An edit passes them through untouched instead:
  // the kind cannot change there, so blanking would patch fields the hidden
  // pills never let the user edit.
  const blanksHiddenFields = (outOfOffice: boolean) =>
    outOfOffice && options.isEdit !== true;

  const outOfOfficeSnapshotFields = (values: EventEditorInitialValues) => {
    const eventKind = eventKindOf(values.eventType);
    const outOfOffice =
      eventKind === 'out_of_office' ? values.outOfOffice : undefined;
    return {
      eventKind,
      autoDeclineMode: outOfOffice?.autoDeclineMode,
      declineMessage: outOfOffice?.declineMessage.trim() ?? '',
    };
  };

  const snapshot = (): EventComposerFormSnapshot => ({
    title: state().title,
    allDay: state().allDay,
    start: state().start,
    end: state().end,
    recurrenceLines: effectiveRecurrenceLines(),
    calendarId: effectiveCalendarId(),
    guestEmails: blanksHiddenFields(isOutOfOffice())
      ? []
      : selectedGuests().map(guestEmail),
    location: blanksHiddenFields(isOutOfOffice()) ? '' : state().location,
    description: blanksHiddenFields(isOutOfOffice()) ? '' : state().description,
    conference: blanksHiddenFields(isOutOfOffice())
      ? 'none'
      : state().conference,
    reminderMinutes: normalizedReminderMinutes(reminderMinutes()),
    ...outOfOfficeSnapshotFields(state()),
    guestPolicy: guestPolicyOf(state()),
  });

  const initialSnapshot = (): EventComposerFormSnapshot => {
    const blanks = blanksHiddenFields(
      eventKindOf(initialValue().eventType) === 'out_of_office'
    );
    return {
      title: initialValue().title,
      allDay: initialValue().allDay,
      start: initialValue().start,
      end: initialValue().end,
      recurrenceLines: initialValue().recurrenceLines,
      calendarId: initialValue().calendarId ?? defaultCalendarId(),
      guestEmails: blanks ? [] : initialGuestEmails(),
      location: blanks ? '' : initialValue().location,
      description: blanks ? '' : initialValue().description,
      conference: blanks ? 'none' : initialValue().conference,
      reminderMinutes: normalizedReminderMinutes(initialReminderMinutes()),
      ...outOfOfficeSnapshotFields(initialValue()),
      guestPolicy: guestPolicyOf(initialValue()),
    };
  };

  const isDirty = createMemo(() =>
    isEventComposerFormDirty(initialSnapshot(), snapshot())
  );

  const invitesNewGuests = () => {
    // An unsaved event has invited nobody yet, no matter how its guest list
    // was seeded: a calendar drag, or an event the assistant proposed.
    if (options.isEdit !== true) return selectedGuests().length > 0;
    const alreadyInvited = new Set(normalizedGuestEmails(initialGuestEmails()));
    return normalizedGuestEmails(selectedGuests().map(guestEmail)).some(
      (email) => !alreadyInvited.has(email)
    );
  };

  const timeChanged = () =>
    initialValue().allDay !== state().allDay ||
    initialValue().start !== state().start ||
    initialValue().end !== state().end;

  // Inviting people to an event that already happened is nearly always a
  // mistake, so the composer says so without blocking the save. Simply
  // reopening a finished event stays quiet: only a new guest or a moved time
  // sends anyone a fresh invitation.
  const pastEventWarning = createMemo(() => {
    if (selectedGuests().length === 0) return undefined;
    if (!invitesNewGuests() && !timeChanged()) return undefined;
    return eventHasEnded(state(), undefined, options.clockTimeZone?.())
      ? pastEventGuestsWarning()
      : undefined;
  });

  const notifyChange = () => options.onChange?.(value());

  const setReminderMinutes = (minutes: number[]) => {
    const normalized = normalizedReminderMinutes(minutes);
    if (arraysEqual(normalized, normalizedReminderMinutes(reminderMinutes()))) {
      return;
    }
    setReminderEdits(normalized);
    notifyChange();
  };
  const replaceState = (next: EventEditorInitialValues) => {
    setState(cloneValue(next));
    notifyChange();
  };

  const setField = <Key extends keyof EventEditorInitialValues>(
    field: Key,
    next: EventEditorInitialValues[Key]
  ) => {
    if (field === 'conference') {
      conferenceDefaultPhase = 'explicit';
      setConferenceHasChoice(true);
    }
    const current = state();
    const value = { ...current, [field]: next };
    if (field === 'calendarId' && next !== current.calendarId) {
      conferenceDefaultPhase = 'calendar';
      const calendar = calendarOptionFor(value.calendarId);
      const capabilities = calendar?.capabilities;
      if (capabilities) {
        conferenceDefaultPhase = 'settled';
        value.conference = conferenceForAccount({
          current: current.conference,
          available: availableCalendarCalls(
            options.macroCallsEnabled?.() ?? true,
            capabilities.conferenceProvider
          ),
          remembered: options.conferencePreference?.value(calendar.accountId),
          initial: false,
        });
      }
      if (capabilities?.autoDecline === false && value.outOfOffice)
        value.outOfOffice = {
          autoDeclineMode: 'decline_none',
          declineMessage: '',
        };
    }
    // A set that leaves every field as it was is not an edit. Writing one
    // anyway hands every reader a new object, and a control that answers a
    // changed value by re-asserting its own selection would set the same field
    // right back — an edit loop the form never settles out of.
    if (field === 'conference') {
      options.conferencePreference?.remember(
        selectedCalendarOption()?.accountId,
        value.conference
      );
    }
    if (sameEditorFields(current, value)) return;
    replaceState(value);
  };

  // Moving a start always preserves the current length, including an edited end.
  const setStart = (start: string) => {
    const current = state();
    replaceState(
      current.allDay
        ? moveAllDayRange(current, start)
        : moveTimedRange(current, start, options.clockTimeZone?.())
    );
  };

  /** Apply a grid resize atomically without changing any other edited field. */
  const setRange = (start: string, end: string) => {
    const current = state();
    if (current.start === start && current.end === end) return;
    replaceState({ ...current, start, end });
  };

  const setEnd = (end: string) => {
    if (end === state().end) return;
    setField('end', end);
  };

  const setAllDay = (allDay: boolean) => {
    const current = state();
    if (allDay === current.allDay) return;
    if (allDay) previousTimedRange = { start: current.start, end: current.end };
    replaceState(convertTimesForAllDay(current, allDay, previousTimedRange));
  };

  const setEventKind = (kind: EventEditorEventKind) => {
    if (kind === eventKind()) return;
    if (kind === 'out_of_office') {
      // The all-day choice carries over: Google has no date-based out-of-office
      // event, so an all-day one is saved as a full-day timed span (see
      // buildEventTime), the same shape Google Calendar stores its own all-day
      // out-of-office events as. The hidden guest, location, and conference
      // values stay in state for a switch back; a save while out of office never
      // submits them.
      replaceState({
        ...state(),
        eventType: 'out_of_office',
        outOfOffice: state().outOfOffice ?? {
          autoDeclineMode: 'decline_none',
          declineMessage: '',
        },
      });
      return;
    }
    replaceState({ ...state(), eventType: undefined });
  };

  const setOutOfOffice = (outOfOffice: EventEditorOutOfOffice) =>
    setField('outOfOffice', outOfOffice);

  const setSelectedGuests = (guests: SelectedEventEditorGuest[]) => {
    batch(() => {
      setSelectedGuestsState(guests);
      setState({
        ...state(),
        guests: guests.map(guestEmail).join(', '),
      });
    });
    notifyChange();
  };

  const changeRecurrenceChoice = (choice: string) => {
    recurrence.changeRecurrenceChoice(choice);
    notifyChange();
  };

  const setCustomConfig: typeof recurrence.setCustomConfig = (next) => {
    recurrence.setCustomConfig(next);
    notifyChange();
  };

  /**
   * The decline behavior a save submits. A create always carries it — its
   * presence is what marks the event out of office. An edit only patches
   * settings the user actually picked: the readback does not expose the
   * stored ones, so an untouched pill must leave the provider's alone.
   */
  const submittedOutOfOffice = (): OutOfOfficeProperties | undefined => {
    if (!isOutOfOffice()) return undefined;
    const current = state().outOfOffice;
    if (options.isEdit === true) {
      const initial = initialValue().outOfOffice;
      if (
        !current ||
        (initial &&
          initial.autoDeclineMode === current.autoDeclineMode &&
          initial.declineMessage.trim() === current.declineMessage.trim())
      ) {
        return undefined;
      }
    }
    const declineMessage = current?.declineMessage.trim();
    return {
      autoDeclineMode: current?.autoDeclineMode ?? 'decline_none',
      ...(declineMessage ? { declineMessage } : {}),
    };
  };

  const conferenceError = () => {
    const requested = state().conference;
    if (
      options.isEdit &&
      requested === initialValue().conference &&
      effectiveCalendarId() === calendarOptionFor(initialValue().calendarId)?.id
    )
      return undefined;
    const capabilities = selectedCalendarOption()?.capabilities;
    if (
      !isOutOfOffice() &&
      capabilities &&
      (requested === 'google_meet' || requested === 'microsoft_teams') &&
      capabilities.conferenceProvider !== requested
    ) {
      return t('calendar.conferenceUnsupported');
    }
    return undefined;
  };

  const canSave = () =>
    recurrence.canSave() &&
    !(
      conferenceDefaultPhase === 'calendar' &&
      (state().conference === 'google_meet' ||
        state().conference === 'microsoft_teams') &&
      !selectedCalendarOption()?.capabilities
    ) &&
    !conferenceError() &&
    (!options.defaultCalendarId ||
      availableCalendarOptions().some(
        (option) => option.id === effectiveCalendarId()
      ));

  // A title the person typed, or one a new event was given, is saved on one
  // line; an edited event's untouched title stays as its calendar has it, so
  // saving other fields never rewrites it.
  const submittedTitle = (title: string) =>
    options.isEdit === true && title === initialValue().title
      ? title
      : singleLineTitle(title);

  const submitValues = (): EventEditorSubmitValues | undefined => {
    const time = recurrence.eventTime();
    if (!time || !canSave()) return undefined;
    const current = state();
    const reminders = reminderUpdate();
    const outOfOffice = submittedOutOfOffice();
    const guestPolicy = guestPolicyOf(current);
    // Outlook calendars have no guest permissions, so a policy picked before
    // switching to one is not sent.
    const guestPolicyChanged =
      !isOutOfOffice() &&
      selectedCalendarOption()?.capabilities?.guestPolicy !== false &&
      !guestPoliciesEqual(guestPolicy, guestPolicyOf(initialValue()));
    const providerConference =
      current.conference === 'macro' ? 'none' : current.conference;
    const initialProviderConference =
      initialValue().conference === 'macro'
        ? 'none'
        : initialValue().conference;
    // A new event has no conferencing to detach, even when it opened with a
    // remembered provider: it sends a provider only when one is chosen.
    const conference =
      isOutOfOffice() ||
      (options.isEdit === true
        ? providerConference === initialProviderConference
        : providerConference === 'none')
        ? undefined
        : providerConference;
    return {
      title: submittedTitle(current.title),
      time,
      recurrenceLines: recurrence.recurrenceLines(),
      calendarId: effectiveCalendarId(),
      guestEmails: blanksHiddenFields(isOutOfOffice())
        ? []
        : selectedGuests().map(guestEmail),
      location: blanksHiddenFields(isOutOfOffice()) ? '' : current.location,
      description: blanksHiddenFields(isOutOfOffice())
        ? ''
        : current.description,
      conferenceChoice: isOutOfOffice() ? 'none' : current.conference,
      ...(conference ? { conference } : {}),
      ...(reminders ? { reminders } : {}),
      ...(outOfOffice ? { outOfOffice } : {}),
      ...(guestPolicyChanged ? { guestPolicy } : {}),
    };
  };

  /**
   * Returns the event's details (what a guest without modify rights cannot
   * change) to their loaded values, keeping the viewer's reminders, guests
   * and guest permissions, so a form whose details just locked holds nothing
   * it cannot save.
   */
  const resetDetails = () => {
    const initial = initialValue();
    previousTimedRange = initial.allDay
      ? undefined
      : { start: initial.start, end: initial.end };
    batch(() => {
      setDetailsRevision((revision) => revision + 1);
      setState({
        ...state(),
        title: initial.title,
        allDay: initial.allDay,
        start: initial.start,
        end: initial.end,
        recurrenceLines: [...initial.recurrenceLines],
        location: initial.location,
        description: initial.description,
        outOfOffice: initial.outOfOffice
          ? { ...initial.outOfOffice }
          : undefined,
      });
      recurrence.replaceInitialValues(initial);
    });
    notifyChange();
  };

  const replaceFromExternal = (next: EventEditorInitialValues) => {
    const cloned = cloneValue(next);
    previousTimedRange = next.allDay
      ? undefined
      : { start: next.start, end: next.end };
    const guests = initialGuestOptions(next.guests, options.guestOptions());
    batch(() => {
      setDetailsRevision((revision) => revision + 1);
      setInitialValue(cloned);
      setState(cloned);
      setInitialGuests(guests);
      setSelectedGuestsState(guests);
      setReminderEdits(undefined);
      recurrence.replaceInitialValues(cloned);
    });
  };

  return {
    state,
    initialValue,
    detailsRevision,
    value,
    calendarOptions: availableCalendarOptions,
    guestOptions: options.guestOptions,
    initialGuests,
    selectedGuests,
    effectiveCalendarId,
    selectedCalendarOption,
    initialConferenceChoice: () => initialValue().conference,
    conferenceHasChoice,
    reminderMinutes,
    preservedReminderCount,
    canAddReminder,
    setReminderMinutes,
    setField,
    setStart,
    setEnd,
    setRange,
    setAllDay,
    eventKind,
    isOutOfOffice,
    setEventKind,
    setOutOfOffice,
    guestPolicy: () => guestPolicyOf(state()),
    setGuestPolicy: (guestPolicy: GuestPolicy) =>
      setField('guestPolicy', guestPolicy),
    resetGuestPolicy: () => setField('guestPolicy', initialValue().guestPolicy),
    setSelectedGuests,
    startForRecurrence: recurrence.startForRecurrence,
    recurrencePresets: recurrence.presets,
    describeRecurrence: recurrence.describeRecurrence,
    recurrenceChoice: recurrence.recurrenceChoice,
    recurrenceOptions: recurrence.recurrenceOptions,
    selectedRecurrenceOption: recurrence.selectedRecurrenceOption,
    customConfig: recurrence.customConfig,
    setCustomConfig,
    changeRecurrenceChoice,
    recurrenceLines: recurrence.recurrenceLines,
    dateRangeError: recurrence.dateRangeError,
    dateRangeIssue: recurrence.dateRangeIssue,
    pastEventWarning,
    eventTime: recurrence.eventTime,
    conferenceError,
    canSave,
    snapshot,
    isDirty,
    submitValues,
    resetDetails,
    replaceFromExternal,
  };
}

export type CalendarEventFormController = ReturnType<
  typeof createCalendarEventFormController
>;
