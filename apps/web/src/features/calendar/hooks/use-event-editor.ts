import { t } from '@app/lib/i18n';
import { startUiOperation } from '@app/observability/ui-operation';
import { getMeetingShareToken } from '@channel/Call/call-link';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { useVisibleCalendarsQuery } from '@queries/calendar/calendars';
import { onCalendarEventCreated } from '@queries/calendar/graphql/mutations';
import {
  type CreateCalendarEventArgs,
  isCalendarEventGone,
  isGuestEditRefused,
  serverIssuedEventId,
  type UpdateCalendarEventArgs,
  useCreateCalendarEventMutation,
  useInviteCalendarEventGuestsMutation,
  useUpdateCalendarEventMutation,
} from '@queries/calendar/mutations';
import { fetchMeeting, useUpdateMeetingMutation } from '@queries/call/meetings';
import type { CalendarUpdateScope } from '@service-email/client';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
} from 'solid-js';
import { match } from 'ts-pattern';
import {
  buildEventTime,
  calendarEventToEditorInitialValues,
  type EventEditorDisabledFields,
  type EventEditorSubmitValues,
} from '../components/composer/event-form-model';
import { eventGuestOptions } from '../components/composer/guest-options';
import { getCalendarCall } from '../core/calendar-call';
import type { CreatedCalendarEvent } from '../core/composer';
import type { ComposerMetadataChanges } from '../core/composer-metadata';
import type { EventReplacementRequest } from '../core/event-replacement';
import {
  isCalendarCallCreationRejected,
  saveCalendarCall,
} from '../queries/save-call';
import {
  type CalendarEvent,
  DEFAULT_CALENDAR_SOURCE,
  reminderCalendarIdOf,
} from '../types';
import { isTimedPointEvent } from '../utils/calendar-date';
import {
  calendarDisplayLabel,
  spansMultipleInboxes,
} from '../utils/calendar-label';
import {
  addedGuestEmails,
  canForwardInvitation,
  type EventGuestEditing,
  eventGuestEditing,
  guestEditsRestricted,
  guestEditsRestrictedMessage,
  guestInviteRestrictionMessage,
  guestInvitesRestrictedReason,
  guestListChanged,
  guestListHidden,
  viewerReplacesGuests,
} from '../utils/event-guest-editing';
import {
  attachCalendarMacroCall,
  calendarGeneratedMacroCallUrl as calendarMacroCallUrl,
  removeCalendarMacroCall,
} from '../utils/macro-call-link';
import { useCalendarSources } from './use-calendar-sources';

const EDIT_DISABLED_FIELDS = {
  calendar: true,
} satisfies EventEditorDisabledFields;

/** What a guest the organizer does not let modify the event cannot change. */
const DETAIL_FIELDS = {
  title: true,
  allDay: true,
  start: true,
  end: true,
  recurrence: true,
  location: true,
  description: true,
  outOfOffice: true,
} satisfies EventEditorDisabledFields;

/**
 * Whether the editor addresses the copy whose reminders Macro's alerts
 * follow and whose guests and conferencing Macro records. Another copy's
 * reminders are Google's own and never fire here, and guests or a Meet link
 * written onto another copy never reach the event Macro shows.
 */
function editsPrimaryCopy(event: CalendarEvent) {
  return reminderCalendarIdOf(event) === event.calendarId;
}

function hasTimeChanged(
  event: CalendarEvent,
  time: EventEditorSubmitValues['time']
) {
  // Compare at the editor's precision, which omits seconds. An unchanged
  // occurrence must not replace the series start or its provider time zone.
  const initialValues = calendarEventToEditorInitialValues(event);
  const initial =
    buildEventTime(initialValues) ?? initialValues.importedPointTime;
  return match([initial, time])
    .with(
      [{ kind: 'timed' }, { kind: 'timed' }],
      ([before, after]) =>
        new Date(before.startsAt).getTime() !==
          new Date(after.startsAt).getTime() ||
        new Date(before.endsAt).getTime() !== new Date(after.endsAt).getTime()
    )
    .with(
      [{ kind: 'allDay' }, { kind: 'allDay' }],
      ([before, after]) =>
        before.startDate !== after.startDate || before.endDate !== after.endDate
    )
    .otherwise(() => true);
}

/**
 * How a save treats the event's Macro call and provider conferencing: the
 * values without a generated call link, and the conference change to send.
 */
function callPlan(
  event: CalendarEvent | undefined,
  values: EventEditorSubmitValues
) {
  const existingMeetingUrl = event ? calendarMacroCallUrl(event) : undefined;
  const cleanContent = removeCalendarMacroCall(values, existingMeetingUrl);
  const wantsMacroCall =
    values.conferenceChoice === 'macro' &&
    !values.outOfOffice &&
    event?.eventType !== 'out_of_office';
  const canManageCall =
    !event || (editsPrimaryCopy(event) && viewerReplacesGuests(event));
  // Older events can carry both a generated Macro link and provider
  // conferencing. Use the saved provider state when the choice moves off the
  // event's call; a save that keeps the event's call leaves its conferencing alone,
  // since Outlook refuses to remove a Teams meeting from an existing event.
  const conference =
    values.conference ??
    (canManageCall &&
    !values.outOfOffice &&
    event?.eventType !== 'out_of_office' &&
    event?.conferenceUrl &&
    (event.conferenceProvider === 'google_meet' ||
      event.conferenceProvider === 'microsoft_teams') &&
    (values.conferenceChoice === 'macro' ||
      values.conferenceChoice === 'none') &&
    values.conferenceChoice !== (getCalendarCall(event)?.kind ?? 'none')
      ? 'none'
      : undefined);
  return {
    existingMeetingUrl,
    cleanContent,
    wantsMacroCall,
    canManageCall,
    conference,
  };
}

interface UseEventEditorProps {
  event: Accessor<CalendarEvent | undefined>;
  onSaved: () => void;
  /** Restore a draft after its optimistic create was accepted locally, then refused. */
  onCreateFailed?: (error: string) => void;
  initialError?: string;
  /**
   * Called with a new event once it exists, under the id the server gave it.
   * A create saved locally first closes the editor before this runs.
   */
  onCreated?: (created: CreatedCalendarEvent) => void;
  macroCallsEnabled: Accessor<boolean>;
  /**
   * Whether the guest-invites rollout is on: a guest the organizer lets
   * invite may add guests, and the organizer may set guest permissions. Off
   * when omitted.
   */
  guestInvitesEnabled?: Accessor<boolean>;
  /** Whether a guest who cannot add guests may forward the invitation. */
  invitationForwardEnabled?: Accessor<boolean>;
  /**
   * The edited event as the calendar now holds it. The lock on its details
   * follows this copy, so a guest whose organizer stops letting guests
   * modify the event loses the details while the editor is open. The edit
   * itself still compares against `event`, the version it opened with.
   */
  syncedEvent?: Accessor<CalendarEvent | undefined>;
  /**
   * Called when the details lock while the editor is open, because the
   * server refused a detail change or the synced event no longer lets the
   * viewer change them, so the form can return them to the event's own
   * instead of holding changes it can no longer save.
   */
  onDetailsLocked?: () => void;
}

/** Shared create/edit query and mutation orchestration for any editor shell. */
export function useEventEditor(props: UseEventEditorProps) {
  const isEdit = () => props.event() !== undefined;
  const initialValues = createMemo(() => {
    const event = props.event();
    return event ? calendarEventToEditorInitialValues(event) : undefined;
  });
  const initialLines = createMemo(() => props.event()?.recurrenceLines ?? []);

  // Event edits also need calendar metadata to resolve reminders that still
  // follow the calendar defaults.
  const calendarsQuery = useVisibleCalendarsQuery();
  const { sourceById } = useCalendarSources();
  const guestOptions = createMemo(() =>
    eventGuestOptions(
      (props.event()?.attendees ?? []).map((guest) => ({
        email: guest.email,
        name: guest.displayName,
      }))
    )
  );
  const writableCalendars = createMemo(
    () => calendarsQuery.data?.filter((calendar) => calendar.isWritable) ?? []
  );
  const spansInboxes = createMemo(() =>
    spansMultipleInboxes(writableCalendars())
  );
  const calendarOptions = createMemo(() => {
    const event = props.event();
    if (event) {
      const calendarId = event.calendarId ?? event.calendar.id;
      const calendars = calendarsQuery.isSuccess ? calendarsQuery.data : [];
      const calendar = calendars.find(
        (candidate) => candidate.id === calendarId
      );
      const reminderCalendar = calendars.find(
        (candidate) => candidate.id === reminderCalendarIdOf(event)
      );
      return [
        {
          id: calendarId,
          accountId: calendar?.emailLinkId ?? event.calendar.emailLinkId,
          provider: calendar?.provider ?? event.calendar.provider,
          capabilities: calendar?.capabilities ?? event.calendar.capabilities,
          label: event.calendar.name || t('calendar.calendarFallbackName'),
          name: event.calendar.name,
          accountLabel: calendar?.emailAddress,
          // The composer shows this swatch: use the color every other surface
          // shows, whichever copy of the event was opened.
          color: sourceById().get(calendarId)?.color ?? event.calendar.color,
          source: sourceById().get(calendarId),
          defaultReminders: reminderCalendar?.defaultReminders,
          isPrimary: calendar?.isPrimary ?? event.calendar.isPrimary,
        },
      ];
    }

    return writableCalendars().map((calendar) => ({
      id: calendar.id,
      accountId: calendar.emailLinkId,
      provider: calendar.provider,
      capabilities: calendar.capabilities,
      label: calendarDisplayLabel(calendar, spansInboxes()),
      name: calendar.name,
      accountLabel: calendar.emailAddress,
      color:
        sourceById().get(calendar.id)?.color ?? DEFAULT_CALENDAR_SOURCE.color,
      source: sourceById().get(calendar.id),
      defaultReminders: calendar.defaultReminders,
      isPrimary: calendar.isPrimary,
    }));
  });

  /**
   * How an edit may change the guest list. Guests written onto a copy other
   * than the primary one never reach the event Macro shows.
   */
  const guestEditing = createMemo<EventGuestEditing>(() => {
    const event = props.event();
    if (!event) return 'replace';
    if (!editsPrimaryCopy(event)) return 'none';
    return eventGuestEditing(event, props.guestInvitesEnabled?.() ?? false);
  });
  const guestsReadOnlyReason = () => {
    const event = props.event();
    const reason = event && guestInvitesRestrictedReason(event);
    if (!reason) return undefined;
    const canForward =
      (props.invitationForwardEnabled?.() ?? false) &&
      canForwardInvitation(event);
    return guestInviteRestrictionMessage(reason, canForward);
  };
  // A refusal means the stored guest policy was newer than the event shown,
  // so the details lock without waiting for the refetch.
  const [detailEditsRefused, setDetailEditsRefused] = createSignal(false);
  const detailsLocked = () => {
    const event = props.event();
    if (!event) return false;
    return (
      detailEditsRefused() ||
      guestEditsRestricted(props.syncedEvent?.() ?? event)
    );
  };
  // The lock can arrive from outside the form, with the synced event, so the
  // form is told rather than asked. The first run has no earlier state and
  // only records the lock the editor opened with.
  createEffect(
    on(detailsLocked, (locked, wasLocked) => {
      if (!locked || wasLocked !== false) return;
      props.onDetailsLocked?.();
      // A refused save already says why.
      if (!detailEditsRefused()) toast.alert(guestEditsRestrictedMessage());
    })
  );

  const updateMeeting = useUpdateMeetingMutation();
  const create = useCreateCalendarEventMutation();
  const update = useUpdateCalendarEventMutation();
  const invite = useInviteCalendarEventGuestsMutation();

  const [pending, setPending] = createSignal(false);
  const [saveError, setSaveError] = createSignal<string | undefined>(
    props.initialError
  );
  const meetingSchedule = (values: EventEditorSubmitValues) =>
    values.time.kind === 'timed'
      ? {
          scheduledStart: values.time.startsAt,
          scheduledEnd: values.time.endsAt,
        }
      : {
          scheduledStart: null,
          scheduledEnd: null,
        };

  const syncScheduledMeeting = async (
    shareToken: string,
    values: EventEditorSubmitValues
  ) => {
    const meeting = await fetchMeeting(shareToken);
    if (!props.macroCallsEnabled()) return;
    const event = props.event();
    const preservesPoint =
      event && isTimedPointEvent(event) && !hasTimeChanged(event, values.time);
    await updateMeeting.mutateAsync({
      meetingId: meeting.id,
      ...(values.time.kind === 'allDay' ? { clearSchedule: true } : {}),
      title: values.title,
      ...(preservesPoint ? {} : meetingSchedule(values)),
    });
  };

  /**
   * The update an edit of `event` sends: what Save writes, and what a
   * replacement carries in place of the saved values.
   */
  const editUpdate = (
    event: CalendarEvent,
    values: EventEditorSubmitValues,
    scope: CalendarUpdateScope | undefined,
    metadata: ComposerMetadataChanges = {}
  ) => {
    const { existingMeetingUrl, cleanContent, wantsMacroCall, conference } =
      callPlan(event, values);
    const effectiveScope: CalendarUpdateScope = scope ?? 'all';
    const targetsOneOccurrence = effectiveScope === 'this_event';
    const initialContent = removeCalendarMacroCall(event, existingMeetingUrl);
    const content =
      event.eventType === 'out_of_office' ||
      (existingMeetingUrl &&
        wantsMacroCall &&
        cleanContent.location === initialContent.location &&
        cleanContent.description === initialContent.description)
        ? {
            location: event.location ?? '',
            description: event.description ?? '',
          }
        : existingMeetingUrl && wantsMacroCall
          ? attachCalendarMacroCall(
              cleanContent,
              existingMeetingUrl,
              existingMeetingUrl
            )
          : cleanContent;

    // A single occurrence has no recurrence of its own, and the provider
    // rejects a recurrence-carrying patch scoped to one event, so recurrence
    // lines only travel with a whole-series edit. Under `this_event` the
    // recurrence controls are read-only, so any diff here is an incidental
    // re-serialization (e.g. a date-dependent preset regenerated by a
    // reschedule), not an intended rule change.
    const recurrenceChanged =
      !targetsOneOccurrence &&
      values.recurrenceLines !== undefined &&
      values.recurrenceLines.join('\n') !== initialLines().join('\n');

    // A guest's additions go out as an invitation, which leaves the rest of
    // the guest list alone; only the organizer's save replaces the list.
    const invitedEmails =
      guestEditing() === 'add'
        ? addedGuestEmails(event, values.guestEmails)
        : [];
    const detailChanges = {
      ...(values.title !== event.title ? { title: values.title } : {}),
      ...(metadata.timeZoneChanged || hasTimeChanged(event, values.time)
        ? { time: values.time }
        : {}),
      ...(content.location !== (event.location ?? '')
        ? { location: content.location }
        : {}),
      ...(content.description !== (event.description ?? '')
        ? { description: content.description }
        : {}),
      ...(recurrenceChanged ? { recurrenceLines: values.recurrenceLines } : {}),
      ...(conference ? { conference } : {}),
      ...(values.outOfOffice ? { outOfOffice: values.outOfOffice } : {}),
      ...(metadata.visibility ? { visibility: metadata.visibility } : {}),
      ...(metadata.transparency ? { transparency: metadata.transparency } : {}),
    };
    const updateArgs = {
      eventId: event.eventId,
      calendarId: event.calendarId,
      scope: effectiveScope,
      recurrenceId: targetsOneOccurrence
        ? (event.recurrenceId ?? event.occurrenceKey)
        : undefined,
      occurrenceKey: targetsOneOccurrence ? event.occurrenceKey : undefined,
      patch: {
        // A guest who may not modify the event sends only their own fields.
        ...(detailsLocked() ? {} : detailChanges),
        ...(guestEditing() === 'replace' &&
        guestListChanged(event, values.guestEmails)
          ? {
              attendees: values.guestEmails.map((email) => ({ email })),
            }
          : {}),
        ...(values.reminders ? { reminders: values.reminders } : {}),
        ...(values.guestPolicy &&
        event.viewerCan.setGuestPolicy &&
        !targetsOneOccurrence
          ? { guestPolicy: values.guestPolicy }
          : {}),
      },
    };
    return { updateArgs, invitedEmails };
  };

  /**
   * Replaces the event with the form's unsaved edits and without its online
   * meeting, which the provider cannot remove from the saved event.
   */
  const replacementRequest = (
    values: EventEditorSubmitValues,
    scope?: CalendarUpdateScope,
    metadata: ComposerMetadataChanges = {}
  ): EventReplacementRequest | undefined => {
    const event = props.event();
    if (!event) return undefined;
    const { patch, recurrenceId } = editUpdate(
      event,
      values,
      scope,
      metadata
    ).updateArgs;
    return {
      target: {
        eventId: event.eventId,
        calendarId: event.calendarId,
        recurrenceId,
      },
      changes: {
        title: patch.title,
        description: patch.description,
        location: patch.location,
        time: patch.time,
        attendees: patch.attendees,
        recurrenceLines: patch.recurrenceLines,
        reminders: patch.reminders,
        ...(patch.visibility ? { visibility: patch.visibility } : {}),
        ...(patch.transparency ? { transparency: patch.transparency } : {}),
      },
    };
  };

  const reportCallFailure = (
    target: Omit<UpdateCalendarEventArgs, 'patch'>,
    values: EventEditorSubmitValues
  ) => {
    let retryPending = false;
    const retry = async () => {
      if (retryPending) return;
      retryPending = true;
      const operation = startUiOperation('calendar.call.retry', {
        attributes: {
          'calendar.event_id': target.eventId,
          'calendar.call.kind': values.conferenceChoice,
        },
      });
      try {
        const patch =
          values.conferenceChoice === 'macro'
            ? { macroCall: true }
            : { conference: values.conferenceChoice };
        await operation.run(() => saveCalendarCall({ ...target, patch }));
        operation.span.setAttr('calendar.call.outcome', 'created');
      } catch {
        operation.span.error('Calendar call retry failed');
        operation.span.setAttr('calendar.call.outcome', 'failed');
        reportCallFailure(target, values);
      } finally {
        retryPending = false;
        operation.afterPaint();
      }
    };
    toast.failure(t('calendar.callLinkNotAdded'), {
      actions: [
        {
          label: t('calendar.retry'),
          onClick: () => fireAndForget(retry(), 'calendar.call.retry'),
        },
      ],
    });
  };

  const save = async (
    values: EventEditorSubmitValues,
    scope?: CalendarUpdateScope,
    metadata: ComposerMetadataChanges = {},
    onCreateFailed = props.onCreateFailed
  ) => {
    if (pending()) return;
    setPending(true);
    setSaveError(undefined);
    const event = props.event();
    const operation = startUiOperation('calendar.call.save', {
      attributes: {
        'calendar.call.kind': values.conferenceChoice,
        'calendar.call.edit': event !== undefined,
      },
    });
    let createRequest: CreateCalendarEventArgs | undefined;
    const {
      existingMeetingUrl,
      cleanContent,
      wantsMacroCall,
      canManageCall,
      conference,
    } = callPlan(event, values);
    const needsCall = () => props.macroCallsEnabled() && wantsMacroCall;
    const addsCall = needsCall() && canManageCall && !existingMeetingUrl;
    if (
      needsCall() &&
      canManageCall &&
      !existingMeetingUrl &&
      values.time.kind === 'timed' &&
      Date.parse(values.time.endsAt) <= Date.parse(values.time.startsAt)
    ) {
      setSaveError(t('calendar.macroCallNeedsDuration'));
      setPending(false);
      operation.cancel();
      return;
    }
    let calendarSaved = false;
    if (event) operation.span.setAttr('calendar.event_id', event.eventId);
    let closed = false;
    const closeAccepted = () => {
      if (closed) return;
      closed = true;
      setSaveError(undefined);
      setPending(false);
      props.onSaved();
    };
    let recoveryReported = false;
    const reportCreateFailure = (error?: unknown) => {
      if (recoveryReported) return;
      recoveryReported = true;
      const message =
        error instanceof Error
          ? error.message
          : t('calendar.createEventFailed');
      if (closed && onCreateFailed) onCreateFailed(message);
      else {
        setSaveError(message);
        toast.failure(t('calendar.createEventFailed'), { subtext: message });
      }
    };
    const createWithoutCall = async (request: CreateCalendarEventArgs) => {
      const {
        macroCall: _macroCall,
        conference: _conference,
        ...withoutCall
      } = request;
      let localId: string | undefined;
      let reported = false;
      const reportCreated = (eventId: string) => {
        if (reported) return;
        reported = true;
        stop();
        props.onCreated?.({ eventId, time: values.time });
        reportCallFailure({ eventId, calendarId: values.calendarId }, values);
      };
      const stop = onCalendarEventCreated((createdLocalId, eventId) => {
        if (createdLocalId === localId) reportCreated(eventId);
      });
      try {
        const created = await operation.run(() =>
          create.mutateAsync({
            ...withoutCall,
            onAccepted: (event) => {
              localId = event.id;
              closeAccepted();
            },
            onRefused: (error) => {
              stop();
              reportCreateFailure(error);
            },
          })
        );
        const eventId = created && serverIssuedEventId(created.id);
        if (eventId) reportCreated(eventId);
        closeAccepted();
      } catch (error) {
        stop();
        throw error;
      }
    };
    try {
      if (!event) {
        const calendar = writableCalendars().find(
          (candidate) => candidate.id === values.calendarId
        );
        const request: CreateCalendarEventArgs = {
          title: values.title,
          time: values.time,
          calendarId: values.calendarId,
          ...(calendar ? { calendar } : {}),
          recurrenceLines: values.recurrenceLines ?? [],
          location: cleanContent.location || undefined,
          description: cleanContent.description || undefined,
          attendees: values.guestEmails.map((email) => ({ email })),
          ...(conference ? { conference } : {}),
          ...(needsCall() ? { macroCall: true } : {}),
          ...(values.reminders ? { reminders: values.reminders } : {}),
          ...(values.outOfOffice ? { outOfOffice: values.outOfOffice } : {}),
          ...(values.guestPolicy ? { guestPolicy: values.guestPolicy } : {}),
          ...(metadata.visibility ? { visibility: metadata.visibility } : {}),
          ...(metadata.transparency
            ? { transparency: metadata.transparency }
            : {}),
          onAccepted: closeAccepted,
          onRefused: (error) => {
            if (
              createRequest &&
              (needsCall() || conference) &&
              isCalendarCallCreationRejected(error)
            ) {
              fireAndForget(
                createWithoutCall(createRequest).catch(reportCreateFailure),
                'calendar.call.save-without-link'
              );
            } else {
              reportCreateFailure(error);
            }
          },
        };
        createRequest = request;
        const created = await operation.run(() => create.mutateAsync(request));
        const eventId = created && serverIssuedEventId(created.id);
        if (eventId) props.onCreated?.({ eventId, time: values.time });
        operation.span.setAttr(
          'calendar.call.outcome',
          needsCall() || conference ? 'requested' : 'none'
        );
        closeAccepted();
        return;
      }
      const { updateArgs, invitedEmails } = editUpdate(
        event,
        values,
        scope,
        metadata
      );
      const updates = Object.keys(updateArgs.patch).length > 0;
      const invites = invitedEmails.length > 0;
      // Keep edits mounted until every write succeeds so a refusal retains the draft.
      if (updates || addsCall) {
        // The call's write detaches the saved provider conference itself and
        // refuses a patch that also names one.
        const { conference: _conference, ...callPatch } = updateArgs.patch;
        await operation.run(() =>
          update.mutateAsync({
            ...updateArgs,
            ...(addsCall ? { patch: { ...callPatch, macroCall: true } } : {}),
          })
        );
      }
      if (invites) {
        await operation.run(() =>
          invite.mutateAsync({
            eventId: updateArgs.eventId,
            calendarId: updateArgs.calendarId,
            guests: invitedEmails.map((email) => ({ email })),
            scope: updateArgs.scope,
            recurrenceId: updateArgs.recurrenceId,
            occurrenceKey: updateArgs.occurrenceKey,
          })
        );
      }
      calendarSaved = true;
      // A recurring series can share one meeting; occurrence edits cannot move it.
      if (
        needsCall() &&
        canManageCall &&
        existingMeetingUrl &&
        scope !== 'this_event'
      ) {
        const shareToken = getMeetingShareToken(existingMeetingUrl);
        if (shareToken)
          await operation.run(() => syncScheduledMeeting(shareToken, values));
      }
      operation.span.setAttr('calendar.call.outcome', 'saved');
      closeAccepted();
    } catch (error) {
      operation.span.error('Calendar call save failed');
      operation.span.setAttr('calendar.call.outcome', 'failed');
      const subtext = error instanceof Error ? error.message : undefined;
      const gone = !calendarSaved && event && isCalendarEventGone(error);
      setSaveError(
        gone
          ? t('calendar.previewEventGone')
          : (subtext ??
              t(
                event
                  ? 'calendar.updateEventFailed'
                  : 'calendar.createEventFailed'
              ))
      );
      if (calendarSaved && event) {
        if (existingMeetingUrl)
          toast.alert(t('calendar.callDetailsNotUpdated'));
        else
          reportCallFailure(
            {
              eventId: event.eventId,
              calendarId: event.calendarId,
              scope: scope ?? 'all',
              recurrenceId: event.recurrenceId ?? event.occurrenceKey,
            },
            values
          );
        closeAccepted();
      } else if (
        event &&
        (addsCall ||
          conference === 'google_meet' ||
          conference === 'microsoft_teams') &&
        isCalendarCallCreationRejected(error)
      ) {
        const { updateArgs, invitedEmails } = editUpdate(
          event,
          values,
          scope,
          metadata
        );
        const { conference: _conference, ...patch } = updateArgs.patch;
        const hadProviderCall =
          event.conferenceProvider === 'google_meet' ||
          event.conferenceProvider === 'microsoft_teams';
        const withoutCall = {
          ...patch,
          ...(hadProviderCall ? { conference: 'none' as const } : {}),
        };
        try {
          if (Object.keys(withoutCall).length > 0) {
            await operation.run(() =>
              update.mutateAsync({ ...updateArgs, patch: withoutCall })
            );
          }
          if (invitedEmails.length > 0) {
            await operation.run(() =>
              invite.mutateAsync({
                eventId: updateArgs.eventId,
                calendarId: updateArgs.calendarId,
                guests: invitedEmails.map((email) => ({ email })),
                scope: updateArgs.scope,
                recurrenceId: updateArgs.recurrenceId,
                occurrenceKey: updateArgs.occurrenceKey,
              })
            );
          }
          reportCallFailure(updateArgs, values);
          closeAccepted();
        } catch {
          toast.failure(t('calendar.updateEventFailed'));
        }
      } else if (
        !event &&
        createRequest &&
        (needsCall() || conference) &&
        isCalendarCallCreationRejected(error)
      ) {
        try {
          await createWithoutCall(createRequest);
        } catch (error) {
          reportCreateFailure(error);
        }
      } else if (!event && closed) {
        reportCreateFailure(error);
      } else if (event && isGuestEditRefused(error)) {
        setDetailEditsRefused(true);
        toast.failure(guestEditsRestrictedMessage());
      } else if (event && isCalendarEventGone(error)) {
        toast.failure(t('calendar.previewEventGone'));
      } else {
        toast.failure(
          event
            ? t('calendar.updateEventFailed')
            : t('calendar.createEventFailed'),
          { subtext }
        );
      }
    } finally {
      setPending(false);
      operation.afterPaint();
    }
  };

  const showRecurringEditNotice = () =>
    isEdit() &&
    ((props.event()?.recurrenceLines.length ?? 0) > 0 ||
      props.event()?.recurrenceId !== undefined);
  const disabledFields = createMemo<EventEditorDisabledFields | undefined>(
    () => {
      const event = props.event();
      if (!event) return undefined;
      const editsOtherCopy = !editsPrimaryCopy(event);
      return {
        ...EDIT_DISABLED_FIELDS,
        ...(detailsLocked() ? DETAIL_FIELDS : {}),
        guests: guestEditing() === 'none',
        conference: editsOtherCopy || !viewerReplacesGuests(event),
        reminders: editsOtherCopy,
      };
    }
  );

  return {
    initialValues,
    disabledFields,
    addOnlyGuests: () => guestEditing() === 'add',
    guestsReadOnlyReason,
    guestListHidden: () => {
      const event = props.event();
      return event !== undefined && guestListHidden(event);
    },
    /** The organizer sets what guests may do; a new event is the viewer's own. */
    guestPolicyEditable: () =>
      (props.guestInvitesEnabled?.() ?? false) &&
      (props.event()?.viewerCan.setGuestPolicy ?? true),
    detailsReadOnlyReason: () =>
      detailsLocked() ? guestEditsRestrictedMessage() : undefined,
    calendarOptions,
    guestOptions,
    showRecurringEditNotice,
    pending,
    saveError,
    save,
    replacementRequest,
  };
}
