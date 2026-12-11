import { ComposerDropTarget } from '@app/features/calendar/components/composer/parts/ComposerDropTarget';
import { hasEveryoneElseDeclined } from '@app/features/calendar/components/EventContent';
import { EventDetails } from '@app/features/calendar/components/EventDetails';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { createGuestInviteController } from '@app/features/calendar/hooks/create-guest-invite-controller';
import {
  useCalendarGuestInvitesFlag,
  useCalendarInvitationForwardFlag,
} from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { CALENDAR_COMPOSER_DOCK_WIDTH } from '@app/features/calendar/primitives/create-calendar-composer-pinning';
import { createCalendarPanelPlacement } from '@app/features/calendar/primitives/create-calendar-panel-placement';
import {
  type CalendarEvent,
  type CalendarTimeFormat,
  reminderCalendarIdOf,
} from '@app/features/calendar/types';
import { findCalendarEventChip } from '@app/features/calendar/utils/composer-focus';
import {
  canDeleteCalendarEvent,
  canEditCalendarEvent,
  canRsvpToCalendarEvent,
} from '@app/features/calendar/utils/event-interaction';
import { eventEmailRecipients } from '@app/features/calendar/utils/guest-emails';
import { handleOpenEventOutsidePress } from '@app/features/calendar/utils/open-event-outside-press';
import { TeamEventDetails } from '@app/features/calendar-team/components/team-event-details';
import { EventGuests } from '@app/features/calendar-view/components/EventGuests';
import { EventJoinRequests } from '@app/features/calendar-view/components/EventJoinRequests';
import { EventRsvpSection } from '@app/features/calendar-view/components/EventRsvpSection';
import { useForwardEventEmail } from '@app/features/calendar-view/components/use-forward-event-email';
import { useOpenEventComposer } from '@app/features/calendar-view/components/use-open-event-composer';
import { copyCalendarEventMention } from '@app/features/calendar-view/copy-event-mention';
import { downloadCalendarEventIcs } from '@app/features/calendar-view/download-event-ics';
import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { focusAfterTrigger } from '@core/component/hover-card-keyboard';
import { toast } from '@core/component/Toast/Toast';
import { isMobile } from '@core/mobile/isMobile';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { openExternalUrl } from '@core/util/url';
import ArrowBendUpRightIcon from '@icon/system/regular/arrow-bend-up-right.svg';
import DownloadSimpleIcon from '@icon/system/regular/download-simple.svg';
import ExclamationIcon from '@icon/system/regular/exclamation-mark.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PencilSimpleIcon from '@icon/system/regular/pencil-simple.svg';
import SidePanelIcon from '@icon/system/regular/sidebar-simple.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import CloseIcon from '@icon/system/regular/x.svg';
import { Popover } from '@kobalte/core/popover';
import { useVisibleCalendarsQuery } from '@queries/calendar/calendars';
import { useDeleteCalendarEventMutation } from '@queries/calendar/mutations';
import type { CalendarDeletionScope } from '@service-email/client';
import type { EventReminderOverride } from '@service-storage/generated/schemas/eventReminderOverride';
import {
  Button,
  CopyButton,
  cn,
  DeleteDialog,
  Layer,
  type ManagedDialogProps,
  RadioGroup,
  useImperativeDialog,
} from '@ui';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  For,
  on,
  Show,
  untrack,
} from 'solid-js';
import { tabbable } from 'tabbable';

interface SelectedEventDetailsProps {
  boundary: HTMLElement;
  anchor: Accessor<HTMLElement | undefined>;
  event: Accessor<CalendarEvent | undefined>;
  /** Changes only when someone chooses another event, not when it is replaced. */
  selection: Accessor<number | undefined>;
  /** Positive monotonic counter when the details were opened from the keyboard. */
  focusRequest?: Accessor<number>;
  timeFormat: Accessor<CalendarTimeFormat>;
  onClose: () => void;
}

/**
 * Renders selected event details in a mobile drawer or anchored popover.
 *
 * Both are keyed on the selection — not the event's id or the view model's
 * object identity — so optimistic cache writes, refetches, a created event's
 * server copy and a move made elsewhere update them in place instead of
 * remounting them (which would close their dialogs and drop focus). When the
 * event leaves the cache entirely (e.g. deleted from another tab) the
 * overlay closes rather than lingering on stale data.
 */
export function SelectedEventDetails(props: SelectedEventDetailsProps) {
  const calendarsQuery = useVisibleCalendarsQuery();
  const defaultReminders = (event: CalendarEvent) =>
    calendarsQuery.isSuccess
      ? calendarsQuery.data?.find(
          (calendar) => calendar.id === reminderCalendarIdOf(event)
        )?.defaultReminders
      : undefined;
  const popoverSelection = createMemo(() =>
    props.anchor() && props.event() ? props.selection() : undefined
  );
  const drawerSelection = createMemo(() =>
    props.event() ? props.selection() : undefined
  );

  return (
    <Show
      when={isMobile()}
      fallback={
        <Show keyed when={popoverSelection()}>
          {(_eventId) => (
            <Show when={props.event()}>
              {(currentEvent) => (
                <Show when={props.anchor()}>
                  {(anchor) => (
                    <EventDetailsPopover
                      boundary={props.boundary}
                      anchor={anchor()}
                      event={currentEvent()}
                      focusRequest={() => props.focusRequest?.() ?? 0}
                      timeFormat={props.timeFormat()}
                      defaultReminders={defaultReminders(currentEvent())}
                      onOpenChange={(open) => {
                        if (!open) props.onClose();
                      }}
                    />
                  )}
                </Show>
              )}
            </Show>
          )}
        </Show>
      }
    >
      <Show keyed when={drawerSelection()}>
        <Show when={props.event()}>
          {(currentEvent) => (
            <EventDetailsDrawer
              boundary={props.boundary}
              anchor={props.anchor()}
              event={currentEvent()}
              focusRequest={() => props.focusRequest?.() ?? 0}
              timeFormat={props.timeFormat()}
              defaultReminders={defaultReminders(currentEvent())}
              onOpenChange={(open) => {
                if (!open) props.onClose();
              }}
            />
          )}
        </Show>
      </Show>
    </Show>
  );
}

interface EventDetailsOverlayProps {
  anchor?: HTMLElement;
  boundary: HTMLElement;
  event: CalendarEvent;
  focusRequest: Accessor<number>;
  timeFormat: CalendarTimeFormat;
  defaultReminders?: EventReminderOverride[];
  onOpenChange: (open: boolean) => void;
}

function EveryoneElseDeclinedNotice(props: {
  event: CalendarEvent;
  canEdit: boolean;
  onDelete: () => void;
  onReschedule: () => void;
}) {
  return (
    <Show
      when={!props.event.teamProjection && hasEveryoneElseDeclined(props.event)}
    >
      <div class="border-edge-muted mx-3 mb-3 grid grid-cols-[1.25rem_minmax(0,1fr)] gap-x-4 rounded-lg border bg-active p-3 text-sm text-ink-muted sm:mt-2 sm:grid-cols-[1rem_minmax(0,1fr)] sm:gap-x-3 sm:text-xs">
        <span
          aria-hidden="true"
          class="flex size-5 shrink-0 items-center justify-center rounded bg-control text-ink-muted sm:size-4"
        >
          <ExclamationIcon class="size-3" />
        </span>
        <div class="flex min-w-0 flex-col gap-4">
          <div role="status" class="font-medium text-ink">
            {t('calendar.everyoneElseDeclined')}
          </div>
          <Show when={props.canEdit}>
            <div class="flex justify-end gap-1">
              <Button variant="ghost" size="sm" onClick={props.onDelete}>
                {t('common.delete')}
              </Button>
              <Button variant="primary" size="sm" onClick={props.onReschedule}>
                {t('calendar.reschedule')}
              </Button>
            </div>
          </Show>
        </div>
      </div>
    </Show>
  );
}

function EventDetailsDrawer(props: EventDetailsOverlayProps) {
  const openEventComposer = useOpenEventComposer();
  const deleteDialog = useDeleteEventDialog({
    event: () => props.event,
    onDeleted: () => props.onOpenChange(false),
  });
  const invites = createGuestInviteController(
    () => props.event,
    useCalendarGuestInvitesFlag(),
    useCalendarInvitationForwardFlag()
  );
  const canEdit = () => canEditCalendarEvent(props.event);
  const canDelete = () => canDeleteCalendarEvent(props.event);
  const canRsvp = () => canRsvpToCalendarEvent(props.event);
  let handoffToOverlay = false;
  const openEditor = () => {
    handoffToOverlay = true;
    const anchor = props.anchor;
    const boundary = props.boundary;
    const eventId = props.event.id;
    openEventComposer({
      event: props.event,
      returnFocus: () =>
        anchor?.isConnected ? anchor : findCalendarEventChip(boundary, eventId),
    });
    props.onOpenChange(false);
  };
  const forwardEventEmail = useForwardEventEmail();
  const forwardByEmail = () =>
    forwardEventEmail(props.event, {
      timeFormat: props.timeFormat,
      closeDetails: () => {
        handoffToOverlay = true;
        props.onOpenChange(false);
      },
    });

  return (
    <MobileDrawer
      side="bottom"
      open
      onOpenChange={(open) => {
        if (
          !open &&
          (deleteDialog.isOpen() ||
            invites.editorOpen() ||
            invites.forwardEditorOpen())
        )
          return;
        // Read anchor and focusRequest before onOpenChange clears selection state.
        const anchor =
          !open && !handoffToOverlay && props.focusRequest() > 0
            ? props.anchor
            : undefined;
        props.onOpenChange(open);
        if (anchor?.isConnected) {
          queueMicrotask(() => {
            if (anchor.isConnected) anchor.focus({ preventScroll: true });
          });
        }
      }}
      preventScroll={false}
      preventScrollbarShift={false}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          aria-label={props.event.title || t('calendar.untitledEvent')}
          class="overflow-hidden"
        >
          <MobileDrawer.Handle class="pb-1" />
          <div class="flex shrink-0 items-center justify-between gap-3 px-6 pb-4">
            <MobileDrawer.Close
              as={Button}
              aria-label={t('calendar.closeEventDetails')}
              variant="ghost"
              size="icon-md"
              class="size-11 rounded-full bg-control text-ink-muted"
            >
              <CloseIcon class="size-5 shrink-0" />
            </MobileDrawer.Close>
            <div class="flex items-center gap-1">
              <Show when={!props.event.teamProjection}>
                <CopyButton
                  aria-label={t('calendar.copyEvent')}
                  tooltip={t('calendar.copyEvent')}
                  variant="ghost"
                  size="icon-md"
                  class="size-11 bg-control text-ink-muted"
                  onClick={() => copyCalendarEventMention(props.event)}
                  icon={<LinkIcon class="size-5 shrink-0" />}
                />
                <Button
                  aria-label={t('calendar.downloadIcs')}
                  tooltip={t('calendar.downloadIcs')}
                  variant="ghost"
                  size="icon-md"
                  class="size-11 bg-control text-ink-muted"
                  onClick={() => downloadCalendarEventIcs(props.event)}
                >
                  <DownloadSimpleIcon class="size-5 shrink-0" />
                </Button>
                <Button
                  aria-label={t('calendar.forwardByEmail')}
                  tooltip={t('calendar.forwardByEmail')}
                  variant="ghost"
                  size="icon-md"
                  class="size-11 bg-control text-ink-muted"
                  onClick={forwardByEmail}
                >
                  <ArrowBendUpRightIcon class="size-5 shrink-0" />
                </Button>
              </Show>
              <Show when={canEdit()}>
                <Button
                  aria-label={t('calendar.detailsEditEvent')}
                  tooltip={t('calendar.detailsEditEvent')}
                  variant="ghost"
                  size="icon-md"
                  class="size-11 bg-control text-ink-muted"
                  onClick={openEditor}
                >
                  <PencilSimpleIcon class="size-5 shrink-0" />
                </Button>
              </Show>
              <Show when={canDelete()}>
                <Button
                  aria-label={deleteEventLabel(props.event)}
                  tooltip={deleteEventLabel(props.event)}
                  variant="ghost"
                  size="icon-md"
                  class="size-11 bg-control text-ink-muted"
                  onClick={deleteDialog.open}
                >
                  <TrashIcon class="size-5 shrink-0" />
                </Button>
              </Show>
            </div>
          </div>
          <MobileDrawer.ScrollBody
            class={canRsvp() ? 'rounded-b-none pb-0' : undefined}
          >
            <EveryoneElseDeclinedNotice
              event={props.event}
              canEdit={canEdit()}
              onDelete={deleteDialog.open}
              onReschedule={openEditor}
            />
            <EventJoinRequests
              eventId={props.event.eventId}
              canModify={canEdit()}
            />
            <div class="px-3">
              <Show
                when={props.event.teamProjection}
                fallback={
                  <EventDetails
                    event={props.event}
                    timeFormat={props.timeFormat}
                    defaultReminders={props.defaultReminders}
                  />
                }
              >
                <TeamEventDetails
                  event={props.event}
                  timeFormat={props.timeFormat}
                  onOpenLink={openExternalUrl}
                />
              </Show>
            </div>
            <Show when={!props.event.teamProjection}>
              <EventGuests
                event={props.event}
                invites={invites}
                closeDetails={() => {
                  handoffToOverlay = true;
                  props.onOpenChange(false);
                }}
              />
            </Show>
          </MobileDrawer.ScrollBody>
          <Show when={canRsvp()}>
            <footer
              class={cn(
                'shrink-0',
                virtualKeyboardVisible()
                  ? 'pb-4'
                  : 'pb-[max(16px,var(--mobile-sheet-safe-padding))]'
              )}
            >
              <EventRsvpSection event={props.event} buttonSize="md" />
            </footer>
          </Show>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}

interface EventDetailsPopoverProps extends EventDetailsOverlayProps {
  anchor: HTMLElement;
}

function useDeleteEventDialog(props: {
  event: Accessor<CalendarEvent>;
  onDeleted: () => void;
}) {
  const dialog = useImperativeDialog(DeleteEventDialog);

  // Reads the event live: the details follow what replaces it, such as a
  // move made elsewhere or a created event's server copy, with this open.
  const open = () =>
    dialog.open(() => ({
      event: props.event(),
      onDeleted: () => {
        dialog.close();
        props.onDeleted();
      },
    }));

  return { open, isOpen: dialog.isOpen };
}

/** A snapshot is the viewer's own copy; deleting it leaves the meeting alone. */
function deleteEventLabel(event: CalendarEvent) {
  return event.isSnapshot
    ? t('calendar.deleteYourCopy')
    : t('calendar.deleteEvent');
}

function deleteScopeOptions(): {
  scope: CalendarDeletionScope;
  label: string;
}[] {
  return [
    { scope: 'this_event', label: t('calendar.thisEvent') },
    {
      scope: 'this_and_following',
      label: t('calendar.thisAndFollowingEvents'),
    },
    { scope: 'all', label: t('calendar.allEvents') },
  ];
}

function reportDeleteFailure(error: Error) {
  toast.failure(t('calendar.deleteEventFailed'), { subtext: error.message });
}

function DeleteEventDialog(
  props: ManagedDialogProps & {
    event: CalendarEvent;
    onDeleted: () => void;
  }
) {
  const isRecurring = () =>
    props.event.recurrenceLines.length > 0 ||
    props.event.recurrenceId !== undefined;
  const [scope, setScope] = createSignal<CalendarDeletionScope>('this_event');
  const deleteEvent = useDeleteCalendarEventMutation({
    onSuccess: () => props.onDeleted(),
    onError: reportDeleteFailure,
  });
  const confirm = () => {
    const effectiveScope = isRecurring() ? scope() : 'all';
    deleteEvent.mutate({
      onRefused: reportDeleteFailure,
      eventId: props.event.eventId,
      calendarId: props.event.calendarId,
      scope: effectiveScope,
      recurrenceId:
        effectiveScope === 'all'
          ? undefined
          : (props.event.recurrenceId ?? props.event.occurrenceKey),
      occurrenceKey:
        effectiveScope === 'all' ? undefined : props.event.occurrenceKey,
    });
  };

  const title = () => props.event.title || t('calendar.untitledEvent');
  const prompt = () => {
    if (props.event.isSnapshot) {
      return t('calendar.deleteYourCopyPrompt', { title: title() });
    }
    const notifies = eventEmailRecipients(props.event).length > 0;
    if (isRecurring()) {
      return notifies
        ? t('calendar.removeEventPromptGuests', { title: title() })
        : t('calendar.removeEventPrompt', { title: title() });
    }
    return notifies
      ? t('calendar.deleteEventPromptGuests', { title: title() })
      : t('calendar.deleteEventPrompt', { title: title() });
  };

  return (
    <DeleteDialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      title={deleteEventLabel(props.event)}
      pending={deleteEvent.isPending}
      onDelete={confirm}
      cancelLabel={t('common.cancel')}
      deleteLabel={t('common.delete')}
    >
      <Show when={isRecurring()} fallback={<p>{prompt()}</p>}>
        <div class="flex flex-col gap-3">
          <p>{prompt()}</p>
          <RadioGroup
            value={scope()}
            onChange={(value) => setScope(value as CalendarDeletionScope)}
            aria-label={t('calendar.deleteRecurringEvent')}
          >
            <For each={deleteScopeOptions()}>
              {(option) => (
                <RadioGroup.Item value={option.scope}>
                  <RadioGroup.ItemControl />
                  <RadioGroup.ItemLabel>{option.label}</RadioGroup.ItemLabel>
                </RadioGroup.Item>
              )}
            </For>
          </RadioGroup>
        </div>
      </Show>
    </DeleteDialog>
  );
}

/**
 * Anchors event details and actions to a rendered calendar event.
 * The calendar viewport contains both the portal and its collision boundary.
 * Wide events can overlap the card so it stays inside that viewport. Details
 * scroll within 32rem or the available height; the RSVP row stays pinned.
 */
function EventDetailsPopover(props: EventDetailsPopoverProps) {
  const openEventComposer = useOpenEventComposer();
  const host = useCalendarComposerHost();
  const [content, setContent] = createSignal<HTMLDivElement>();
  const pinned = () => host?.cardPinned() ?? false;
  const { drag, docked, dockRect, anchorRect, maxHeight } =
    createCalendarPanelPlacement({
      kind: 'event-card',
      boundary: () => host?.boundary() ?? props.boundary,
      dock: () => host?.dock(),
      surface: content,
      anchor: () =>
        props.anchor.isConnected
          ? props.anchor.getBoundingClientRect()
          : undefined,
      pinned,
      disabled: () => !host || host.sessions.state.transitioning,
      onPin: () => host?.setCardPinned(true),
      onUnpin: () => host?.setCardPinned(false),
      onStart: () => {
        host?.setDrag(drag);
      },
      onFinish: () => {
        host?.setDrag(undefined);
      },
    });
  const deleteDialog = useDeleteEventDialog({
    event: () => props.event,
    onDeleted: () => props.onOpenChange(false),
  });
  const invites = createGuestInviteController(
    () => props.event,
    useCalendarGuestInvitesFlag(),
    useCalendarInvitationForwardFlag()
  );
  const canEdit = () => canEditCalendarEvent(props.event);
  const canDelete = () => canDeleteCalendarEvent(props.event);
  const openEditor = () => {
    const anchor = props.anchor;
    const eventId = props.event.id;
    openEventComposer({
      event: props.event,
      anchorRect: () =>
        anchor.isConnected ? anchor.getBoundingClientRect() : undefined,
      returnFocus: () =>
        anchor.isConnected
          ? anchor
          : findCalendarEventChip(host?.boundary() ?? props.boundary, eventId),
    });
    props.onOpenChange(false);
  };
  const focusCard = () => {
    const card = content();
    if (card?.isConnected) card.focus({ preventScroll: true });
  };
  // The card is portaled, so the page's tab order passes it by: Shift+Tab
  // from its start goes back to the event, and Tab past its end goes on to
  // what follows the event. Leaving it by focus keeps it open. Editors and
  // menus that open inside the card keep their own Tab order.
  const leaveCardByTab = (event: KeyboardEvent) => {
    if (event.key !== 'Tab' || event.defaultPrevented) return;
    const card = content();
    if (!card) return;
    const anchor =
      props.anchor.isConnected && !props.anchor.closest('[inert]')
        ? props.anchor
        : findCalendarEventChip(
            host?.boundary() ?? props.boundary,
            props.event.id
          );
    if (!anchor) return;
    const controls = tabbable(card).filter(
      (control) => control.closest('[role="dialog"]') === card
    );
    if (event.shiftKey) {
      if (event.target !== card && event.target !== controls[0]) return;
      anchor.focus({ preventScroll: true });
    } else {
      if (event.target !== (controls.at(-1) ?? card)) return;
      if (!focusAfterTrigger(anchor, card))
        anchor.focus({ preventScroll: true });
    }
    if (!card.contains(document.activeElement)) event.preventDefault();
  };
  // Re-activating the already-open event chip by keyboard keeps the popover
  // mounted; move focus into the card again without remounting it.
  createEffect(
    on(
      () => props.focusRequest(),
      (request) => {
        if (request > 0) focusCard();
      },
      { defer: true }
    )
  );
  const forwardEventEmail = useForwardEventEmail();
  const forwardByEmail = () =>
    forwardEventEmail(props.event, {
      timeFormat: props.timeFormat,
      closeDetails: () => props.onOpenChange(false),
    });

  return (
    <Popover
      getAnchorRect={anchorRect}
      boundary={() => host?.boundary() ?? props.boundary}
      open
      onOpenChange={(open) => {
        // Keep the popover mounted while its delete dialog or guest editor
        // is open.
        if (
          !open &&
          (deleteDialog.isOpen() ||
            invites.editorOpen() ||
            invites.forwardEditorOpen())
        )
          return;
        props.onOpenChange(open);
        if (!open) host?.setCardPinned(false);
      }}
      placement="right-start"
      gutter={docked() ? 0 : 8}
      // Flip only to the other side, never to an end alignment: sections
      // that arrive after opening (join requests) change the
      // height, and an end fallback would re-place the popover from below
      // the event to above it. Slide keeps a tall popover in view instead.
      flip={!docked() && !drag.state.position && 'left-start'}
      slide={!docked() && !drag.state.position}
      overlap={!docked()}
      fitViewport
    >
      <Popover.Portal mount={host?.boundary() ?? props.boundary}>
        <Show when={drag.state.active && drag.target()}>
          {(bounds) => (
            <ComposerDropTarget
              bounds={bounds()}
              active={drag.state.overTarget}
            />
          )}
        </Show>
        <Layer depth={3}>
          <Popover.Content
            ref={setContent}
            class="portal-scope menu-surface z-modal flex w-96 max-w-[var(--kb-popper-content-available-width)] flex-col outline-none keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
            classList={{
              'rounded-none border-r border-edge shadow-none': docked(),
            }}
            style={{
              height: docked() ? `${dockRect()?.height ?? 0}px` : undefined,
              width: docked()
                ? `${dockRect()?.width ?? CALENDAR_COMPOSER_DOCK_WIDTH}px`
                : undefined,
              'max-height': `${maxHeight()}px`,
            }}
            onKeyDown={leaveCardByTab}
            onInteractOutside={(event) => {
              if (pinned()) event.preventDefault();
              else handleOpenEventOutsidePress(event);
            }}
            onOpenAutoFocus={(event) => {
              // Aims can arrive while the keyboard is elsewhere — arrow-key
              // scanning in the inbox previews a calendar notification here,
              // and auto-focusing the popover would silence the list's
              // navigation hotkeys (hotkey scope follows focus). Mouse clicks
              // also leave focus alone so the grid never jumps. Keyboard
              // activation focuses the labelled card itself so the next Tab
              // reaches its actions without popping the first button's tooltip.
              // Read signals untracked: Kobalte dispatches this synchronously
              // inside createFocusScope's createEffect, so tracking a signal
              // here would re-run that effect and fire onCloseAutoFocus while
              // the card is still open.
              event.preventDefault();
              untrack(() => {
                if (props.focusRequest() > 0) focusCard();
              });
            }}
            onFocusOutside={(event) => {
              // Deep links open this popover while their freshly-opened
              // split is still claiming focus; that focus movement lands
              // outside the popover and would dismiss it on arrival. Focus
              // alone never closes the details — pointer interaction
              // outside or Escape still does.
              event.preventDefault();
            }}
            onCloseAutoFocus={(event) => {
              const shouldRestoreFocus = !event.defaultPrevented;
              event.preventDefault();
              if (shouldRestoreFocus && props.anchor.isConnected) {
                props.anchor.focus({ preventScroll: true });
              }
            }}
          >
            <Show when={!docked()}>
              <Popover.Arrow class="fill-surface" />
            </Show>
            <div class="flex min-h-0 flex-1 flex-col overflow-hidden rounded-[inherit]">
              <Popover.Title class="sr-only">
                {props.event.title || t('calendar.untitledEvent')}
              </Popover.Title>
              <div
                class="flex shrink-0 cursor-grab touch-none select-none items-center justify-end gap-1 px-2 pt-2"
                onPointerDown={drag.start}
              >
                <Show when={host}>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={
                      pinned()
                        ? t('calendar.unpinEventDetails')
                        : t('calendar.pinEventDetails')
                    }
                    tooltip={
                      pinned()
                        ? t('calendar.unpinEventDetails')
                        : t('calendar.pinEventDetails')
                    }
                    aria-pressed={pinned()}
                    onClick={() => {
                      drag.reset();
                      host?.setCardPinned(!pinned());
                    }}
                  >
                    <SidePanelIcon class="size-4" />
                  </Button>
                </Show>
                <div class="min-h-7 flex-1" />
                <Show when={!props.event.teamProjection}>
                  <CopyButton
                    aria-label={t('calendar.copyEvent')}
                    tooltip={t('calendar.copyEvent')}
                    variant="ghost"
                    size="icon-sm"
                    class="text-ink-muted"
                    onClick={() => copyCalendarEventMention(props.event)}
                    icon={<LinkIcon class="size-4 shrink-0" />}
                  />
                  <Button
                    aria-label={t('calendar.downloadIcs')}
                    tooltip={t('calendar.downloadIcs')}
                    variant="ghost"
                    size="icon-sm"
                    class="text-ink-muted"
                    onClick={() => downloadCalendarEventIcs(props.event)}
                  >
                    <DownloadSimpleIcon class="size-4 shrink-0" />
                  </Button>
                  <Button
                    aria-label={t('calendar.forwardByEmail')}
                    tooltip={t('calendar.forwardByEmail')}
                    variant="ghost"
                    size="icon-sm"
                    class="text-ink-muted"
                    onClick={forwardByEmail}
                  >
                    <ArrowBendUpRightIcon class="size-4 shrink-0" />
                  </Button>
                </Show>
                <Show when={canEdit()}>
                  <Button
                    aria-label={t('calendar.detailsEditEvent')}
                    tooltip={t('calendar.detailsEditEvent')}
                    variant="ghost"
                    size="icon-sm"
                    class="text-ink-muted"
                    onClick={openEditor}
                  >
                    <PencilSimpleIcon class="size-4 shrink-0" />
                  </Button>
                </Show>
                <Show when={canDelete()}>
                  <Button
                    aria-label={deleteEventLabel(props.event)}
                    tooltip={deleteEventLabel(props.event)}
                    variant="ghost"
                    size="icon-sm"
                    class="text-ink-muted"
                    onClick={deleteDialog.open}
                  >
                    <TrashIcon class="size-4 shrink-0" />
                  </Button>
                </Show>
                {/* Kobalte names the button "Dismiss" unless it gets an aria-label. */}
                <Popover.CloseButton
                  as={Button}
                  aria-label={t('calendar.closeEventDetails')}
                  tooltip={t('calendar.closeEventDetails')}
                  variant="ghost"
                  size="icon-sm"
                  class="rounded-md text-ink-muted"
                >
                  <CloseIcon class="size-4 shrink-0" />
                </Popover.CloseButton>
              </div>
              <div class="min-h-0 flex-auto overflow-y-auto overscroll-contain">
                <EveryoneElseDeclinedNotice
                  event={props.event}
                  canEdit={canEdit()}
                  onDelete={deleteDialog.open}
                  onReschedule={openEditor}
                />
                <EventJoinRequests
                  eventId={props.event.eventId}
                  canModify={canEdit()}
                />
                <div class="px-3 pb-3">
                  <Show
                    when={props.event.teamProjection}
                    fallback={
                      <EventDetails
                        event={props.event}
                        timeFormat={props.timeFormat}
                        defaultReminders={props.defaultReminders}
                      />
                    }
                  >
                    <TeamEventDetails
                      event={props.event}
                      timeFormat={props.timeFormat}
                      onOpenLink={openExternalUrl}
                    />
                  </Show>
                </div>
                <Show when={!props.event.teamProjection}>
                  <EventGuests
                    event={props.event}
                    invites={invites}
                    closeDetails={() => props.onOpenChange(false)}
                  />
                </Show>
              </div>
              <div class="shrink-0">
                <Show when={!props.event.teamProjection}>
                  <EventRsvpSection event={props.event} />
                </Show>
              </div>
            </div>
          </Popover.Content>
        </Layer>
      </Popover.Portal>
    </Popover>
  );
}
