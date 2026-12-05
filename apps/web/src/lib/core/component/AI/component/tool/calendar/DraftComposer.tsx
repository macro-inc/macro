/**
 * The calendar event composer for a drafted `CreateCalendarEvent` call, with
 * no opinion about where the draft came from or where the decision goes.
 *
 * Chat mounts it over a pending user tool and finishes the call through the
 * cognition endpoints; an agent session mounts it over a review elicitation
 * and answers the agent. Both hand in a {@link UserToolReviewSink}; the
 * composer only knows how to edit the draft and what the two buttons mean.
 */

import type { CreateCalendarEventFormControllerOptions } from '@app/features/calendar/components/composer/create-calendar-event-form-controller';
import {
  type EventEditorSubmitValues,
  eventDateValidationError,
} from '@app/features/calendar/components/composer/event-form-model';
import { eventGuestOptions } from '@app/features/calendar/components/composer/guest-options';
import { ComposerRoot } from '@app/features/calendar/components/composer/parts/ComposerRoot';
import type { ComposerMetadataChanges } from '@app/features/calendar/core/composer-metadata';
import { useCalendarSources } from '@app/features/calendar/hooks/use-calendar-sources';
import { useCalendarGuestInvitesFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { useConnectCalendar } from '@app/features/calendar/hooks/use-connect-calendar';
import {
  inTimeZoneKeepingMoments,
  isValidComposerTimeZone,
} from '@app/features/calendar/primitives/composer-time-zone';
import { createAgentComposer } from '@app/features/calendar/primitives/create-agent-composer';
import { DEFAULT_CALENDAR_SOURCE } from '@app/features/calendar/types';
import {
  calendarDisplayLabel,
  spansMultipleInboxes,
} from '@app/features/calendar/utils/calendar-label';
import { useCalendarPreferences } from '@app/features/calendar/utils/preferences';
import { AgentComposer } from '@app/features/calendar/views/composer/AgentComposer';
import { MobileAgentComposer } from '@app/features/calendar/views/composer/mobile/MobileAgentComposer';
import { useDefaultTimeZone } from '@app/features/calendar-time-zone/calendar-time-zone';
import {
  deviceTimeZone,
  isSameTimeZone,
} from '@app/features/calendar-time-zone/core/time-zone';
import { t } from '@app/lib/i18n';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { useUserId } from '@core/context/user';
import { useAddInboxFlow } from '@core/email-link';
import { calendarConsentScopes } from '@core/email-link/consent';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { useVisibleCalendarsQuery } from '@queries/calendar/calendars';
import { useEmailLinksQuery } from '@queries/email/link';
import type { CreateCalendarEvent } from '@service-cognition/generated/tools/types';
import { Button, Layer } from '@ui';
import {
  createEffect,
  createMemo,
  ErrorBoundary,
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import type { UserToolReviewSink } from '../user-tool-review';
import { CalendarToolEventPreview } from './EventPreview';
import {
  createCalendarEventToEditorInitialValues,
  editorSubmitValuesToCreateCalendarEvent,
} from './event-form-adapter';

export type CalendarDraftComposerProps = {
  /** The draft as the agent wrote it. */
  initialData: CreateCalendarEvent;
  /** Where edits, the confirmation and the rejection go. */
  sink: UserToolReviewSink<CreateCalendarEvent>;
  /** Capture edits before a surrounding stack navigates or submits. */
  registerDraftReader?: (reader: () => CreateCalendarEvent | undefined) => void;
  /** The same validated form snapshot used by individual creation. */
  registerSubmitReader?: (
    reader: () => Promise<CreateCalendarEvent | undefined>
  ) => void;
  /** A key for the preview's synthetic event; the call's id in practice. */
  previewKey: string;
  /** Show the calendar preview under the form. On by default. */
  showPreview?: boolean;
  /** The Macro event this draft created, once the create is confirmed. */
  createdEventId?: string;
};

function CalendarDraftComposerFallback() {
  return (
    <Layer depth={2}>
      <div
        role="status"
        aria-label={t('calendar.draftLoadingEditor')}
        aria-busy="true"
        class="flex min-h-64 flex-col gap-6 rounded-xl border border-edge-muted bg-surface p-4 shadow-sm"
      >
        <span class="sr-only">{t('calendar.draftLoadingEditor')}</span>

        <div class="flex flex-col gap-4">
          <div class="flex items-center gap-2">
            <div class="skeleton-shimmer h-8 w-28 rounded-full bg-skeleton" />
            <div class="skeleton-shimmer h-8 w-28 rounded-full bg-skeleton" />
            <div class="skeleton-shimmer h-8 w-16 rounded-full bg-skeleton" />
          </div>
          <div class="skeleton-shimmer h-6 w-2/5 rounded-md bg-skeleton" />
          <div class="skeleton-shimmer h-3 w-3/4 rounded-full bg-skeleton" />
        </div>

        <div class="flex flex-wrap gap-2">
          <div class="skeleton-shimmer h-7 w-24 rounded-full bg-skeleton" />
          <div class="skeleton-shimmer h-7 w-28 rounded-full bg-skeleton" />
          <div class="skeleton-shimmer h-7 w-20 rounded-full bg-skeleton" />
          <div class="skeleton-shimmer h-7 w-24 rounded-full bg-skeleton" />
        </div>

        <div class="mt-auto flex justify-end gap-3">
          <div class="skeleton-shimmer h-8 w-16 rounded-full bg-skeleton" />
          <div class="skeleton-shimmer h-8 w-28 rounded-full bg-skeleton" />
        </div>
      </div>
    </Layer>
  );
}

function CalendarDraftComposerContent(props: CalendarDraftComposerProps) {
  const [preferences] = useCalendarPreferences();
  const defaultTimeZone = useDefaultTimeZone();
  const resolveAppLink = useMacroMentionLinkResolver();
  const calendarsQuery = useVisibleCalendarsQuery();
  const { sourceById } = useCalendarSources();
  const linksQuery = useEmailLinksQuery();
  const userId = useUserId();
  const startAddInbox = useAddInboxFlow();
  const connectCalendar = useConnectCalendar();
  const calendars = () => (calendarsQuery.isSuccess ? calendarsQuery.data : []);
  const links = () =>
    linksQuery.isSuccess
      ? linksQuery.data.links.filter((link) => link.provider !== 'IMAP')
      : [];
  const loadingCalendars = () =>
    calendarsQuery.isPending || linksQuery.isPending;
  const calendarLoadFailed = () => calendarsQuery.isError || linksQuery.isError;
  const retryCalendarData = () => {
    if (calendarsQuery.isError)
      fireAndForget(calendarsQuery.refetch(), 'ai-calendar-compose');
    if (linksQuery.isError)
      fireAndForget(linksQuery.refetch(), 'ai-calendar-compose');
  };
  const primaryInbox = () =>
    links().find((link) => link.macro_id === userId() && link.is_primary);
  const primaryNeedsAccess = () =>
    primaryInbox()?.needs_reauth || primaryInbox()?.needs_calendar_permission;
  const requestedInbox = () => {
    if (!props.initialData.calendarId) return primaryInbox();
    const calendar = calendars().find(
      (calendar) => calendar.id === props.initialData.calendarId
    );
    return links().find((link) => link.id === calendar?.emailLinkId);
  };
  const requestedNeedsAccess = () =>
    requestedInbox()?.needs_reauth ||
    requestedInbox()?.needs_calendar_permission;
  // The tool mints the Macro call when it executes, so the composer offers the
  // choice under the same flag as the calendar's own event composer.
  // Guest permissions roll out with guest invites.
  const guestInvitesEnabled = useCalendarGuestInvitesFlag();
  let agent: ReturnType<typeof createAgentComposer<CreateCalendarEvent>>;

  const interactionLocked = () => agent?.locked() ?? !props.sink.canAct();

  const guestOptions = createMemo(() =>
    eventGuestOptions(props.initialData.attendees ?? [])
  );
  const writableCalendars = createMemo(() =>
    calendars().filter((calendar) => {
      const link = links().find((link) => link.id === calendar.emailLinkId);
      return (
        calendar.isWritable &&
        link &&
        !link.needs_reauth &&
        !link.needs_calendar_permission
      );
    })
  );
  // Nothing will sync and nothing can be chosen: no inbox of theirs holds the
  // requested calendar, none has a calendar they can write to, and none is
  // still discovering its first calendars.
  const noCalendarToChoose = () =>
    !requestedInbox() &&
    writableCalendars().length === 0 &&
    !agent.model.calendarFirstSync();
  const unavailableNotice = () => {
    const canChoose = agent.model.showsCalendarChoice();
    if (requestedNeedsAccess())
      return canChoose
        ? t('calendar.draftReconnectOrChoose')
        : t('calendar.draftReconnect');
    return canChoose
      ? t('calendar.draftWaitOrChoose')
      : t('calendar.draftWait');
  };
  const calendarsSpanInboxes = () => spansMultipleInboxes(writableCalendars());
  const calendarOptions = createMemo(() =>
    writableCalendars().map((calendar) => ({
      id: calendar.id,
      provider: calendar.provider,
      capabilities: calendar.capabilities,
      label: calendarDisplayLabel(calendar, calendarsSpanInboxes()),
      color:
        sourceById().get(calendar.id)?.color ?? DEFAULT_CALENDAR_SOURCE.color,
      defaultReminders: calendar.defaultReminders,
      isPrimary: calendar.isPrimary,
    }))
  );

  // Undefined while the primary inbox still needs access: the choice is the
  // user's until then.
  const defaultCalendarId = () =>
    primaryNeedsAccess()
      ? undefined
      : writableCalendars().find(
          (calendar) =>
            calendar.emailLinkId === primaryInbox()?.id && calendar.isPrimary
        )?.id;

  // The card edits the event in its own zone, the one the agent gave it, or
  // else the person's, as the composer does a new event: its times arrive as
  // moments and are rewritten there as the same moments. In the device's zone
  // nothing changes, and a moment that zone cannot hold (a repeated
  // daylight-saving hour) stays in the device's.
  const toolTimeZone =
    props.initialData.time.kind === 'timed'
      ? (props.initialData.time.timeZone ?? undefined)
      : undefined;
  const eventZone =
    toolTimeZone && isValidComposerTimeZone(toolTimeZone)
      ? toolTimeZone
      : defaultTimeZone();
  const deviceValues = createCalendarEventToEditorInitialValues(
    props.initialData
  );
  const time = props.initialData.time;
  const zoneValues = isSameTimeZone(eventZone, deviceTimeZone() ?? '')
    ? undefined
    : inTimeZoneKeepingMoments(
        deviceValues,
        eventZone,
        time.kind === 'timed'
          ? { start: new Date(time.startsAt), end: new Date(time.endsAt) }
          : undefined
      );
  const formOptions: CreateCalendarEventFormControllerOptions = {
    initialValue: zoneValues ?? deviceValues,
    calendarOptions,
    defaultCalendarId,
    guestOptions,
    // The rule, its end date included, is in the event's zone; clock times
    // already there give its weekday as they are.
    recurrenceTimeZone: zoneValues ? eventZone : toolTimeZone,
    clockInRecurrenceTimeZone: zoneValues !== undefined,
    onChange: () => {
      if (interactionLocked()) return;
      const args = currentArgs();
      if (args) props.sink.onEdit?.(args);
    },
  };

  function currentArgs(
    values?: EventEditorSubmitValues,
    metadata?: ComposerMetadataChanges
  ) {
    if (!values) {
      const prepared = agent?.model.submission();
      if (agent && !prepared) return undefined;
      values = prepared?.values ?? controller.submitValues();
      metadata = prepared?.changes;
    }
    return values
      ? editorSubmitValuesToCreateCalendarEvent(
          values,
          props.initialData,
          guestInvitesEnabled() &&
            controller.selectedCalendarOption()?.capabilities?.guestPolicy !==
              false,
          metadata
        )
      : undefined;
  }

  agent = createAgentComposer({
    form: formOptions,
    get timeFormat() {
      return preferences.timeFormat;
    },
    timeZone: zoneValues ? eventZone : undefined,
    get guestPolicyEditable() {
      return guestInvitesEnabled();
    },
    canAct: props.sink.canAct,
    prepare: currentArgs,
    onExecute: props.sink.onExecute,
    onReject: props.sink.onReject,
  });
  const controller = agent.controller;
  let calendarInitialized = false;
  createEffect(() => {
    const calendars = calendarOptions();
    if (calendarInitialized || calendars.length === 0) return;
    calendarInitialized = true;
    // Resolve the provider-default conference after the calendar catalog loads.
    // A requested calendar must still exist, and without a request the primary
    // inbox's calendar is the default; when neither resolves the selection stays
    // empty so the user chooses explicitly.
    const requested = props.initialData.calendarId;
    const selected = requested
      ? calendars.find((calendar) => calendar.id === requested)
      : calendars.find((calendar) => calendar.id === defaultCalendarId());
    if (selected) controller.setField('calendarId', selected.id);
  });

  const previewSubmission = createMemo(() => agent.model.submission());
  const previewTimeZone = () => {
    if (previewSubmission()?.changes.timeZoneChanged)
      return agent.model.timeZone();
    const original = props.initialData.time;
    return original.kind === 'timed'
      ? (original.timeZone ?? agent.model.timeZone())
      : undefined;
  };
  const previewValidationError = () => {
    const state = controller.state();
    return (
      eventDateValidationError(state) ??
      controller.dateRangeError() ??
      (agent.model.timeZoneRangeInvalid()
        ? t('calendar.invalidTimeZoneRange')
        : undefined) ??
      (state.title.trim() ? undefined : t('calendar.previewMissingTitle')) ??
      controller.conferenceError() ??
      (controller.selectedCalendarOption() || !agent.model.showsCalendarChoice()
        ? undefined
        : t('calendar.chooseCalendar'))
    );
  };

  props.registerDraftReader?.(currentArgs);
  props.registerSubmitReader?.(async () => currentArgs());

  const status = () => (
    <>
      <Show when={props.sink.lockedNotice()}>
        {(notice) => (
          <p class="px-4 pt-3 text-xs text-ink-disabled">{notice()}</p>
        )}
      </Show>
      <Show when={!controller.selectedCalendarOption()}>
        <div
          role="status"
          class="flex flex-wrap items-center gap-2 px-4 pt-3 text-sm text-ink-muted"
        >
          <Show
            when={!calendarLoadFailed()}
            fallback={
              <>
                <span>{t('calendar.draftCalendarsFailed')}</span>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={retryCalendarData}
                >
                  {t('common.tryAgain')}
                </Button>
              </>
            }
          >
            <Show
              when={!loadingCalendars()}
              fallback={t('calendar.draftLoadingCalendars')}
            >
              <span>
                {noCalendarToChoose()
                  ? t('calendar.draftNoCalendar')
                  : unavailableNotice()}
              </span>
              <Show when={requestedNeedsAccess() && requestedInbox()}>
                {(link) => (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() =>
                      fireAndForget(
                        startAddInbox({
                          scopes: calendarConsentScopes(link()),
                          provider: link().provider,
                          reconnectLinkId: link().id,
                          emailAddress: link().email_address,
                          purpose: 'calendar',
                        }),
                        'add-inbox'
                      )
                    }
                  >
                    {t('calendar.draftReconnectCalendar')}
                  </Button>
                )}
              </Show>
              <Show when={!requestedInbox()}>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => fireAndForget(connectCalendar(), 'add-inbox')}
                >
                  {t('calendar.draftConnectCalendar')}
                </Button>
              </Show>
            </Show>
          </Show>
        </div>
      </Show>
    </>
  );

  onCleanup(() => props.sink.onDispose?.());

  return (
    <Layer depth={2}>
      <div class="@container w-full">
        <div
          class="flex min-h-0 w-full flex-col gap-4"
          classList={{
            '@3xl:grid @3xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]':
              !isTouchDevice() && props.showPreview !== false,
          }}
        >
          <Show
            when={isTouchDevice()}
            fallback={
              <Layer depth={3}>
                <div
                  data-calendar-tool-composer
                  class="menu-surface flex min-h-80 max-h-128 min-w-0 flex-col overflow-hidden"
                >
                  {status()}
                  <ComposerRoot model={agent.model} class="min-h-0 flex-1">
                    <AgentComposer
                      onCancel={() =>
                        fireAndForget(agent.cancel(), 'ai-calendar-compose')
                      }
                      resolveAppLink={resolveAppLink}
                    />
                  </ComposerRoot>
                </div>
              </Layer>
            }
          >
            <MobileAgentComposer
              model={agent.model}
              resolveAppLink={resolveAppLink}
              onCancel={() =>
                fireAndForget(agent.cancel(), 'ai-calendar-compose')
              }
            >
              {status()}
            </MobileAgentComposer>
          </Show>
          <Show when={props.showPreview !== false}>
            <ErrorBoundary
              fallback={
                <div class="flex h-96 items-center justify-center rounded-xl border border-edge-muted bg-surface p-4 text-center text-xs text-ink-muted shadow-sm">
                  {t('calendar.previewUnavailable')}
                </div>
              }
            >
              <CalendarToolEventPreview
                controller={controller}
                eventId={`calendar-tool-preview:${props.previewKey}`}
                submission={() => previewSubmission()?.values}
                validationError={previewValidationError}
                showPeriodLabel
                showNavigationControls
                timeZone={previewTimeZone()}
                class={
                  isTouchDevice()
                    ? 'h-96 min-w-0 shrink-0'
                    : 'h-96 min-w-0 shrink-0 @3xl:h-full'
                }
                createdEventId={props.createdEventId}
              />
            </ErrorBoundary>
          </Show>
        </div>
      </div>
    </Layer>
  );
}

/** Query-scoped boundary for the calendar draft composer. */
export function CalendarDraftComposer(props: CalendarDraftComposerProps) {
  return (
    <Suspense fallback={<CalendarDraftComposerFallback />}>
      <CalendarDraftComposerContent {...props} />
    </Suspense>
  );
}
