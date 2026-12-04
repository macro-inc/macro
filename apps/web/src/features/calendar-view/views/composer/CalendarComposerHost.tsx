import { useEntryState } from '@app/components/app/split-layout/entry-state';
import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import { CalendarComposerHostContext } from '@app/features/calendar/context/calendar-composer-host-context';
import type { CalendarComposerPreview } from '@app/features/calendar/core/composer-preview';
import { createCalendarComposerPinning } from '@app/features/calendar/primitives/create-calendar-composer-pinning';
import { createCalendarComposerSession } from '@app/features/calendar/primitives/create-calendar-composer-session';
import {
  createCalendarPanelState,
  type PinnedCalendarOccurrence,
} from '@app/features/calendar/primitives/create-calendar-panel-state';
import type { ComposerHeaderDrag } from '@app/features/calendar/primitives/create-composer-header-drag';
import { createPinnedComposerSelection } from '@app/features/calendar/primitives/create-pinned-composer-selection';
import type { CalendarEvent } from '@app/features/calendar/types';
import { t } from '@app/lib/i18n';
import { useBeforeLeave } from '@app/lib/split-router';
import { TraceFlow } from '@app/observability/flow';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createAutomaticReloadHold } from '@core/util/reloadForNewerBuild';
import { confirmDialog } from '@ui';
import {
  type Accessor,
  createSignal,
  getOwner,
  onCleanup,
  onMount,
  type ParentProps,
  Show,
} from 'solid-js';
import { CalendarComposerSurface } from './CalendarComposerSurface';

/** Calendar-owned placement and dismissal; the editor survives grid and pin changes. */
export function CalendarComposerHost(props: ParentProps) {
  const owner = getOwner();
  const [boundary, setBoundary] = createSignal<HTMLElement>();
  const [dock, setDock] = createSignal<HTMLElement>();
  const [drag, setDrag] = createSignal<ComposerHeaderDrag>();
  const sessions = createCalendarComposerSession({
    confirmDiscard: () =>
      confirmDialog(
        {
          title: t('calendar.discardTitle'),
          body: t('calendar.discardBody'),
          confirmLabel: t('calendar.discard'),
          cancelLabel: t('calendar.keepEditing'),
          tone: 'danger',
        },
        { owner }
      ),
  });
  const [preview, setPreview] = createSignal<{
    owner: symbol;
    read: Accessor<CalendarComposerPreview | undefined>;
    event?: CalendarEvent;
  }>();
  const pinning = createCalendarComposerPinning({
    boundary,
    requested: () => sessions.state.pinned,
    enabled: () => !isTouchDevice(),
  });
  const calendarView = useCalendarView();
  const [pinnedOccurrence, setPinnedOccurrence] = useEntryState<
    PinnedCalendarOccurrence | undefined
  >('calendar.pinnedOccurrence', { default: undefined });
  const selection = createPinnedComposerSelection({
    event: calendarView.selectedEvent,
    anchor: calendarView.selectedEventAnchor,
    enabled: () => !isTouchDevice(),
    pinnedSession: () =>
      pinning.pinned() ? sessions.state.session : undefined,
    replacePinned: sessions.replacePinned,
    open: sessions.open,
  });
  const panels = createCalendarPanelState({
    event: calendarView.selectedEvent,
    sessions,
    open: selection.open,
    pinnedOccurrence,
    setPinnedOccurrence,
    invalidatedOccurrence: calendarView.invalidatedOccurrence,
  });
  useBeforeLeave(async ({ signal, onCommit }) => {
    const session = sessions.state.session;
    if (!session) return true;
    const approved = await session.guard.confirmClose();
    if (!approved || signal.aborted) return false;
    onCommit(() => sessions.completeClose(session.key));
    return true;
  });
  createAutomaticReloadHold(sessions.hasUnsavedChanges);
  onMount(() => {
    const beforeUnload = (event: BeforeUnloadEvent) => {
      if (!sessions.hasUnsavedChanges()) return;
      event.preventDefault();
      event.returnValue = '';
    };
    window.addEventListener('beforeunload', beforeUnload);
    onCleanup(() => window.removeEventListener('beforeunload', beforeUnload));
  });

  return (
    <CalendarComposerHostContext.Provider
      value={{
        sessions,
        previewOwner: () => preview()?.owner,
        preview: () => preview()?.read(),
        previewEvent: () => preview()?.event,
        bindPreview: (owner, read, event) => {
          if (read) setPreview({ owner, read, event });
          else if (preview()?.owner === owner) setPreview(undefined);
        },
        canPinComposer: pinning.canPin,
        composerPinned: pinning.pinned,
        boundary,
        dock,
        setDock,
        drag,
        setDrag,
        cardPinned: panels.cardPinned,
        setCardPinned: panels.setCardPinned,
        leftPanelPinned: () =>
          sessions.state.session ? pinning.pinned() : panels.leftPanelPinned(),
        open: (request) =>
          panels.open({
            ...request,
            returnFocus:
              request.returnFocus ??
              (document.activeElement instanceof HTMLElement
                ? document.activeElement
                : undefined),
          }),
      }}
    >
      <div
        ref={setBoundary}
        data-calendar-composer-host=""
        data-calendar-composer-open={Boolean(sessions.state.session)}
        tabindex="-1"
        class="relative flex size-full min-h-0 min-w-0 flex-col outline-none"
      >
        {props.children}
      </div>
      <Show keyed when={sessions.state.session}>
        {(session) => (
          <TraceFlow name="calendar.composer">
            <CalendarComposerSurface session={session} />
          </TraceFlow>
        )}
      </Show>
    </CalendarComposerHostContext.Provider>
  );
}
