import { useDefaultTimeZoneState } from '@app/features/calendar-time-zone/calendar-time-zone';
import {
  deviceTimeZone,
  isSameTimeZone,
} from '@app/features/calendar-time-zone/core/time-zone';
import { usePending } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import type { CalendarUpdateScope } from '@service-email/client';
import { batch } from 'solid-js';
import type { StandaloneComposerProps } from '../../CalendarComposerEditor';
import { useDayDraftRange } from '../../context/day-draft-range-context';
import {
  useCalendarGuestInvitesFlag,
  useCalendarInvitationForwardFlag,
} from '../../hooks/use-calendar-ui-flag';
import { useEventEditor } from '../../hooks/use-event-editor';
import { useSyncedCalendarEvent } from '../../hooks/use-synced-calendar-event';
import { inTimeZoneKeepingMoments } from '../../primitives/composer-time-zone';
import { createCalendarComposerSetup } from '../../primitives/create-calendar-composer-setup';
import { createComposerLateTimeZone } from '../../primitives/create-composer-late-time-zone';
import { createComposerSuggestions } from '../../primitives/create-composer-suggestions';
import { defaultComposerValues } from '../../primitives/default-composer-values';
import { useCalendarPreferences } from '../../utils/preferences';

/** Construct one editor model for either layout; views retain DOM and placement ownership. */
export function createStandaloneComposerSetup(props: StandaloneComposerProps) {
  const dayDraftRange = useDayDraftRange();
  const [preferences] = useCalendarPreferences();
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
  });
  const isEdit = () => props.event !== undefined;
  const defaultTimeZone = useDefaultTimeZoneState();
  // A new event starts in the person's own zone. Its draft times arrive in the
  // device's zone (the grid's, or a suggestion's), so they are rewritten as
  // the same moments there. In the device's zone nothing changes, and a slot
  // that zone cannot hold (a repeated daylight-saving hour) stays in the
  // device's.
  const personalZoneOf = (zone: string) =>
    isEdit() || isSameTimeZone(zone, deviceTimeZone() ?? '') ? undefined : zone;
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
        calendarOptions: editor.calendarOptions,
        guestOptions: editor.guestOptions,
      },
    },
    () => ({
      get pending() {
        return editor.pending();
      },
      get isEdit() {
        return isEdit();
      },
      get timeFormat() {
        return preferences.timeFormat;
      },
      // The existing form's wall-clock fields use the viewer's local zone.
      initialMetadata: {
        visibility: props.event?.visibility,
        transparency: props.event?.transparency,
        timeZone: newEventTimeZone,
      },
      get disabledFields() {
        return editor.disabledFields();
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
      onSubmit: (values, scope, metadata) =>
        fireAndForget(
          editor.save(values, scope, metadata),
          'calendar-composer-save'
        ),
      onDirtyChange: (dirty) => props.onDirtyChange?.(dirty),
      onCalendarChange: (id, color) => props.onCalendarChange?.(id, color),
    })
  );
  dayDraftRange?.bind(model);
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
      controller.replaceFromExternal({
        ...controller.state(),
        ...(inZone ?? values),
      });
    },
  });
  fireAndForget(suggestions.completion, 'calendar-composer-suggestions');
  if (!isEdit()) {
    const lateTimeZone = createComposerLateTimeZone({
      known: defaultTimeZone.known,
      busy: () => model.when.state.active !== undefined || editor.pending(),
      isDirty: model.isDirty,
      apply: () => {
        const zone = personalZoneOf(defaultTimeZone.timeZone());
        const inZone = zone
          ? inTimeZoneKeepingMoments(controller.state(), zone)
          : undefined;
        if (!zone || !inZone) return;
        batch(() => {
          if (!model.replaceTimeZone(zone)) return;
          controller.replaceFromExternal(inZone);
          newEventTimeZone = zone;
        });
      },
    });
    fireAndForget(lateTimeZone.completion, 'calendar-composer-time-zone');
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
