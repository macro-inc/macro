import { useDefaultTimeZoneState } from '@app/features/calendar-time-zone/calendar-time-zone';
import {
  deviceTimeZone,
  isSameTimeZone,
} from '@app/features/calendar-time-zone/core/time-zone';
import { createDeviceTimeZone } from '@app/features/calendar-time-zone/device-time-zone';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { useOptionalUserContext } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import type { CalendarUpdateScope } from '@service-email/client';
import { batch, createMemo, onCleanup } from 'solid-js';
import type { StandaloneComposerProps } from '../../CalendarComposerEditor';
import { useDayDraftRange } from '../../context/day-draft-range-context';
import type { CalendarComposerPreview } from '../../core/composer-preview';
import type { ComposerRecovery } from '../../core/composer-session';
import {
  useCalendarGuestInvitesFlag,
  useCalendarInvitationForwardFlag,
} from '../../hooks/use-calendar-ui-flag';
import { useEventEditor } from '../../hooks/use-event-editor';
import { useSyncedCalendarEvent } from '../../hooks/use-synced-calendar-event';
import {
  inTimeZoneKeepingMoments,
  rezonedComposerDraft,
  withComposerTimeZone,
} from '../../primitives/composer-time-zone';
import { createCalendarComposerSetup } from '../../primitives/create-calendar-composer-setup';
import { createComposerLateTimeZone } from '../../primitives/create-composer-late-time-zone';
import { createComposerSuggestions } from '../../primitives/create-composer-suggestions';
import { createComposerZoneFollow } from '../../primitives/create-composer-zone-follow';
import { defaultComposerValues } from '../../primitives/default-composer-values';
import { calendarGeneratedMacroCallUrl as calendarMacroCallUrl } from '../../utils/macro-call-link';
import {
  useCalendarConferencePreference,
  useCalendarPreferences,
} from '../../utils/preferences';
import { eventRecurrenceZone } from '../../utils/recurrence';

/** Construct one editor model for either layout; views retain DOM and placement ownership. */
export function createStandaloneComposerSetup(props: StandaloneComposerProps) {
  const dayDraftRange = useDayDraftRange();
  const [preferences] = useCalendarPreferences();
  const user = useOptionalUserContext();
  const conferencePreference = useCalendarConferencePreference(() =>
    user?.userId()
  );
  const guestInvitesEnabled = useCalendarGuestInvitesFlag();
  const forwardEnabled = useCalendarInvitationForwardFlag();
  const saved = () => {
    props.onSaved?.();
    props.onClose();
  };
  const editor = useEventEditor({
    event: () => props.event,
    macroCallsEnabled: () => true,
    guestInvitesEnabled,
    invitationForwardEnabled: forwardEnabled,
    syncedEvent: useSyncedCalendarEvent(() => props.event),
    onDetailsLocked: () => model.resetDetails(),
    onCreated: (created) => props.onCreated?.(created),
    onSaved: saved,
    initialError: props.initialError,
  });
  const isEdit = () => props.event !== undefined;
  const defaultTimeZone = useDefaultTimeZoneState();
  // A new event starts in the person's own zone. Its draft times arrive in the
  // device's zone (the grid's, or a suggestion's), so they are rewritten as
  // the same moments there. In the device's zone nothing changes, and a slot
  // that zone cannot hold (a repeated daylight-saving hour) stays in the
  // device's.
  const personalZoneOf = (zone: string) =>
    isEdit() ||
    props.initialMetadata?.timeZone ||
    isSameTimeZone(zone, deviceTimeZone() ?? '')
      ? undefined
      : zone;
  const personalZone = personalZoneOf(defaultTimeZone.timeZone());
  const newEventValues =
    props.initialValues ?? defaultComposerValues(new Date(), true);
  const newEventInZone = personalZone
    ? inTimeZoneKeepingMoments(newEventValues, personalZone)
    : undefined;
  let newEventTimeZone = newEventInZone ? personalZone : undefined;
  const initial = editor.initialValues() ?? newEventInZone ?? newEventValues;
  const { controller, model } = createCalendarComposerSetup(
    {
      form: {
        initialValue: initial,
        isEdit: isEdit(),
        conferenceIsDefault:
          !props.event &&
          (props.useConferencePreference || !props.initialValues),
        calendarOptions: editor.calendarOptions,
        conferencePreference,
        macroCallsEnabled: () => true,
        guestOptions: editor.guestOptions,
        // Before the composer gives the form its clock, the clock is the
        // zone the composer opens in.
        recurrenceZone: (clockTimeZone) =>
          props.event &&
          eventRecurrenceZone(
            props.event,
            clockTimeZone ?? props.initialMetadata?.timeZone
          ),
      },
    },
    () => ({
      get pending() {
        return editor.pending();
      },
      get existingConference() {
        const event = props.event;
        if (!event) return undefined;
        return {
          url: calendarMacroCallUrl(event) ?? event.conferenceUrl ?? '',
          start: event.start,
          end: event.end,
          accountEmail: event.calendar.emailAddress,
          provider: event.conferenceUrl ? event.conferenceProvider : undefined,
        };
      },
      get isEdit() {
        return isEdit();
      },
      get eventColor() {
        return props.event?.color;
      },
      get timeFormat() {
        return preferences.timeFormat;
      },
      // The existing form's wall-clock fields use the viewer's local zone.
      initialMetadata: {
        visibility: props.event?.visibility,
        transparency: props.event?.transparency,
        timeZone: newEventTimeZone,
        ...props.initialMetadata,
      },
      get disabledFields() {
        return editor.disabledFields();
      },
      get organizer() {
        const event = props.event;
        if (!event) {
          const email = controller.selectedCalendarOption()?.accountLabel;
          return email ? { email } : undefined;
        }
        const attendee = event.attendees.find((guest) => guest.isOrganizer);
        const email = event.organizerEmail ?? attendee?.email;
        return email
          ? {
              email,
              name: event.organizerName ?? attendee?.displayName ?? undefined,
            }
          : undefined;
      },
      get attendees() {
        return props.event?.attendees;
      },
      get addOnlyGuests() {
        return editor.addOnlyGuests();
      },
      get guestsReadOnlyReason() {
        return editor.guestsReadOnlyReason();
      },
      get guestListHidden() {
        return editor.guestListHidden();
      },
      get guestPolicyEditable() {
        return editor.guestPolicyEditable();
      },
      get detailsReadOnlyReason() {
        return editor.detailsReadOnlyReason();
      },
      get showRecurringEditNotice() {
        return editor.showRecurringEditNotice();
      },
      onSubmit: (values, scope, metadata) => {
        const draft: Omit<ComposerRecovery, 'id' | 'error'> = {
          initialValues: structuredClone({
            ...controller.value(),
            calendarId: controller.effectiveCalendarId(),
          }),
          initialMetadata: {
            timeZone: model.timeZone(),
            visibility: model.visibility(),
            transparency: model.transparency(),
          },
        };
        fireAndForget(
          editor.save(
            values,
            scope,
            metadata,
            props.onCreateFailed
              ? (error) =>
                  props.onCreateFailed?.({
                    ...draft,
                    id: crypto.randomUUID(),
                    error,
                  })
              : undefined
          ),
          'calendar-composer-save'
        );
      },
      onDirtyChange: (dirty) => props.onDirtyChange?.(dirty),
      onCalendarChange: (id, color) => props.onCalendarChange?.(id, color),
    })
  );
  dayDraftRange?.bind(model);
  const preview = createMemo<CalendarComposerPreview | undefined>(
    (previous) => {
      const raw = controller.eventTime();
      if (!raw) return previous;
      const time = withComposerTimeZone(raw, model.state(), model.timeZone());
      if (!time) return previous;
      const calendarId = controller.effectiveCalendarId();
      return {
        start: time.kind === 'allDay' ? time.startDate : time.startsAt,
        end: time.kind === 'allDay' ? time.endDate : time.endsAt,
        allDay: time.kind === 'allDay',
        title: model.state().title || t('calendar.agendaUntitled'),
        calendarId,
        calendar: controller.selectedCalendarOption()?.source,
        color: model.calendarColor(),
      };
    }
  );
  props.onPreviewReady?.(preview);
  onCleanup(() => props.onPreviewReady?.(undefined));
  const suggestions = createComposerSuggestions({
    suggestion: isEdit() ? undefined : props.suggestedValues,
    isDirty: model.isDirty,
    apply: (values) => {
      const inZone = newEventTimeZone
        ? inTimeZoneKeepingMoments(values, newEventTimeZone)
        : values;
      // A suggested moment the person's zone cannot hold moves the draft back
      // to the device's zone, where its clock times are what was suggested.
      if (!inZone) model.setTimeZone(deviceTimeZone() ?? 'UTC');
      if (values.conference !== undefined)
        controller.setField('conference', values.conference);
      controller.replaceFromExternal({
        ...controller.state(),
        ...(inZone ?? values),
      });
    },
  });
  fireAndForget(suggestions.completion, 'calendar-composer-suggestions');
  // A time picker that closes leaves 'when' active with nothing open.
  const busy = () => {
    const active = model.when.state.active;
    return (active !== undefined && active !== 'when') || editor.pending();
  };
  // An untouched draft moves to the zone it would open in now, keeping its
  // moments, which are read in the zone it is written in: the device may
  // already be elsewhere.
  const moveToOpeningZone = () => {
    const personal = personalZoneOf(defaultTimeZone.timeZone());
    const zone = personal ?? deviceTimeZone();
    const from = model.timeZone();
    if (!zone) return;
    if (!isSameTimeZone(zone, from)) {
      const inZone = rezonedComposerDraft(controller.state(), from, zone);
      if (!inZone || !model.replaceTimeZone(zone)) return;
      controller.replaceFromExternal(inZone);
    }
    newEventTimeZone = personal;
  };
  if (!isEdit() && !props.initialMetadata?.timeZone) {
    const lateTimeZone = createComposerLateTimeZone({
      known: defaultTimeZone.known,
      busy,
      isDirty: model.isDirty,
      apply: () => batch(moveToOpeningZone),
    });
    fireAndForget(lateTimeZone.completion, 'calendar-composer-time-zone');
  }
  if (!props.initialMetadata?.timeZone) {
    const deviceZone = createDeviceTimeZone();
    createComposerZoneFollow({
      zones: () => [deviceZone(), defaultTimeZone.timeZone()],
      busy,
      isDirty: model.isDirty,
      apply: () => batch(moveToOpeningZone),
    });
  }
  usePending('calendar.composer.suggestions', suggestions.pending);
  return {
    model,
    saveError: editor.saveError,
    replacementRequest: (scope?: CalendarUpdateScope) => {
      const submission = model.submission(scope);
      if (!submission) return;
      return editor.replacementRequest(
        submission.values,
        submission.scope,
        submission.changes
      );
    },
    suggestionsPending: suggestions.pending,
    guestInvitesEnabled,
    forwardEnabled,
    saved,
  };
}
