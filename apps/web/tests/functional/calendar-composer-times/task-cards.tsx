import { CalendarGrid } from '@app/features/calendar/components/CalendarGrid';
import type { CalendarSessionBlock } from '@app/features/calendar/core/calendar-session';
import type { CalendarTask } from '@app/features/calendar/core/calendar-task';
import type { CalendarEvent } from '@app/features/calendar/types';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { SessionDetailsOverlay } from '@app/features/calendar-view/session-details';
import { SessionDetailsPopover } from '@app/features/calendar-view/views/session-details';
import { TaskDueCard } from '@app/features/calendar-view/views/shared/task-due-card';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { createSignal, Show } from 'solid-js';

const EVENT: CalendarEvent = {
  id: 'event-1',
  eventId: 'event-1',
  occurrenceKey: '2026-12-11',
  isCancelled: false,
  isReadOnly: true,
  attendees: [],
  guestPolicy: {
    canModify: false,
    canInviteOthers: false,
    canSeeOtherGuests: false,
  },
  viewerCan: {
    editDetails: false,
    inviteGuests: false,
    organize: false,
    removeGuests: false,
    rsvp: false,
    setGuestPolicy: false,
  },
  sourceCalendarIds: [],
  recurrenceLines: [],
  title: '[dev-verify] All-day event',
  start: '2026-12-09',
  end: '2026-12-12',
  allDay: true,
  calendar: { id: 'calendar', name: 'Calendar', color: '#517be6' },
  visibleCalendars: [],
};

/** Real grid and overlay; only the persistence and task-opening boundaries are supplied. */
export function CalendarTaskCardsFixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  const params = new URLSearchParams(location.search);
  const [completed, setCompleted] = createSignal(
    params.get('state') === 'completed'
  );
  const task = (): CalendarTask => ({
    id: 'task-1',
    title: params.has('long')
      ? '[dev-verify] Prepare the launch checklist and review every remaining dependency before handoff'
      : '[dev-verify] Review launch checklist',
    due: new Date(2026, 11, 11),
    timed: false,
    completed: completed(),
  });
  const own = params.get('owner') !== 'other';
  const added = params.has('added');
  const dueTask = (): CalendarTaskItem => ({
    ...task(),
    canceled: false,
    entity: {
      id: 'task-1',
      name: task().title,
      ownerId: 'fixture-user',
      type: 'document',
      fileType: 'md',
      subType: { type: 'task' },
      properties: [
        {
          id: SYSTEM_PROPERTY_IDS.DUE_DATE,
          definition: {
            id: SYSTEM_PROPERTY_IDS.DUE_DATE,
            display_name: 'Due Date',
            data_type: 'DATE',
            is_metadata: false,
            is_multi_select: false,
            is_system: true,
            owner: { scope: 'system' },
            specific_entity_type: null,
            created_at: '1970-01-01T00:00:00.000Z',
            updated_at: '1970-01-01T00:00:00.000Z',
          },
          value: {
            type: 'Date',
            value: '2026-12-11T12:00:00Z',
            has_time: false,
          },
        },
      ],
    },
  });
  const [dueVisible, setDueVisible] = createSignal(true);
  const [dueAnchor, setDueAnchor] = createSignal<HTMLElement>();
  const [planned, setPlanned] = createSignal(false);
  const [saved, setSaved] = createSignal(0);
  const [removedDue, setRemovedDue] = createSignal(0);
  const dueCard = () => (
    <TaskDueCard
      task={dueTask()}
      canEdit={own}
      canComplete={own && !completed()}
      canPlan={own}
      canRemove={added}
      overdue
      onSave={async () => {
        setSaved((n) => n + 1);
        if (params.has('move-due')) setDueVisible(false);
      }}
      onOpen={() => setOpened((n) => n + 1)}
      onComplete={() => setCompleted(true)}
      onClose={() => setDueAnchor(undefined)}
      onPlan={() => setPlanned(true)}
      onRemove={() => {
        setDueVisible(false);
        setRemovedDue((n) => n + 1);
        setDueAnchor(undefined);
      }}
    />
  );
  const [opened, setOpened] = createSignal(0);
  const [selected, setSelected] = createSignal<HTMLElement>();
  const [start, setStart] = createSignal(new Date(2026, 11, 11, 23, 30));
  const [end, setEnd] = createSignal(new Date(2026, 11, 12, 0, 30));
  const [seconds, setSeconds] = createSignal<number | undefined>(
    params.get('state') === 'running' ? 1458 : undefined
  );
  const [logged, setLogged] = createSignal(false);
  const [removed, setRemoved] = createSignal(false);
  const block = (): CalendarSessionBlock => ({
    id: 'session-1',
    blockId: 'task-session:session-1',
    taskId: task().id,
    task: task(),
    start: start(),
    end: end(),
    kind: params.get('state') === 'future' ? 'planned' : 'missed',
    movable: !completed(),
  });
  return (
    <div class="h-screen bg-panel p-4 text-ink">
      <div class="h-[700px]">
        <CalendarGrid
          initialDate={new Date(2026, 11, 11)}
          events={[EVENT]}
          eventsById={new Map([[EVENT.id, EVENT]])}
          settings={{
            initialView: 'timeGridWeek',
            showTimedDueCheck: !isTouchDevice(),
            showWeekends: true,
            weekStartsOn: 1,
            timeFormat: '12-hour',
            useNarrowDayHeaders: false,
            useNarrowEventContent: false,
          }}
          selection={{
            color: '#517be6',
            onEventSelect: () => {},
            onDateSelect: () => {},
          }}
          taskDues={{
            tasks: dueVisible() ? [task()] : [],
            isOverdue: () => true,
            canComplete: () => !completed(),
            complete: () => setCompleted(true),
            open: (_id, anchor) => {
              setOpened((n) => n + 1);
              setDueAnchor(anchor);
            },
          }}
          taskSessions={{
            blocks: removed() ? [] : [block()],
            canPlan: true,
            canComplete: () => !completed(),
            complete: () => setCompleted(true),
            timerSeconds: () => seconds(),
            select: (_id, element) => setSelected(element),
            mounted: () => {},
            change: () => {},
          }}
        />
      </div>
      <output data-testid="planned">{String(planned())}</output>
      <output data-testid="due-saved">{saved()}</output>
      <output data-testid="due-removed">{removedDue()}</output>
      <Show when={dueAnchor()} keyed>
        {(anchor) => (
          <Show
            when={isTouchDevice()}
            fallback={
              <SessionDetailsPopover
                anchor={() => anchor}
                returnFocus={() =>
                  anchor
                    .closest('.fc')
                    ?.querySelector<HTMLElement>(
                      '.fc-day[data-date="2026-12-11"]'
                    ) ?? undefined
                }
                title={task().title}
                onClose={() => setDueAnchor(undefined)}
              >
                {dueCard()}
              </SessionDetailsPopover>
            }
          >
            <MobileDrawer
              side="bottom"
              open
              restoreFocus
              finalFocusEl={anchor}
              onOpenChange={(open) => {
                if (!open) setDueAnchor(undefined);
              }}
            >
              <MobileDrawer.Portal>
                <MobileDrawer.Overlay />
                <MobileDrawer.Content aria-label={task().title}>
                  <MobileDrawer.Handle />
                  <MobileDrawer.ScrollBody class="p-4">
                    {dueCard()}
                  </MobileDrawer.ScrollBody>
                </MobileDrawer.Content>
              </MobileDrawer.Portal>
            </MobileDrawer>
          </Show>
        )}
      </Show>
      <output data-testid="due-opened">{opened()}</output>
      <output data-testid="task-completed">{String(completed())}</output>
      <output data-testid="session-start">{start().toISOString()}</output>
      <output data-testid="session-end">{end().toISOString()}</output>
      <output data-testid="session-logged">{String(logged())}</output>
      <Show when={selected()} keyed>
        {(anchor) => (
          <SessionDetailsOverlay
            anchor={() => anchor}
            title={task().title}
            block={block()}
            when=""
            timeFormat="12-hour"
            timerSeconds={seconds()}
            timerDisabled={false}
            startDisabled={false}
            logLabel={params.get('state') === 'future' ? undefined : 'Log 1h'}
            canComplete={!completed()}
            onComplete={() => setCompleted(true)}
            onOpenTask={() => setOpened((n) => n + 1)}
            onChangeTime={(span) => {
              setStart(span.start);
              setEnd(span.end);
            }}
            onStartTimer={() => setSeconds(0)}
            onStopTimer={() => setSeconds(undefined)}
            onLog={() => setLogged(true)}
            onRemove={() => {
              setRemoved(true);
              setSelected(undefined);
            }}
            onClose={() => setSelected(undefined)}
          />
        )}
      </Show>
    </div>
  );
}
