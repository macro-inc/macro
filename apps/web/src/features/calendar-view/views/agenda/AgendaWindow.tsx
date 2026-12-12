import { AgendaDayHeader } from '@app/features/calendar/components/agenda/AgendaDayHeader';
import { AgendaSessionRow } from '@app/features/calendar/components/agenda/AgendaSessionRow';
import { AgendaSkeletonRows } from '@app/features/calendar/components/agenda/AgendaSkeleton';
import { AgendaTaskRow } from '@app/features/calendar/components/agenda/AgendaTaskRow';
import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import {
  isSessionDayItem,
  sessionDayItem,
} from '@app/features/calendar/core/calendar-session';
import {
  isTaskDayItem,
  taskDayItem,
} from '@app/features/calendar/core/calendar-task';
import { useCalendarOccurrenceData } from '@app/features/calendar/hooks/use-calendar-occurrence-data';
import type { CalendarTaskSelection } from '@app/features/calendar/hooks/use-calendar-task-flags';
import {
  type CalendarTaskFlags,
  useCalendarTaskFlags,
} from '@app/features/calendar/hooks/use-calendar-task-flags';
import { useCalendarSessionsFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { useTeamOooEvents } from '@app/features/calendar/hooks/use-team-ooo';
import {
  agendaEventsByDay,
  agendaWindow,
  clipAgendaWindow,
  groupAgendaDays,
} from '@app/features/calendar/primitives/agenda-window';
import type { CalendarWeekStart } from '@app/features/calendar/types';
import { getCalendarSupportedRange } from '@app/features/calendar/utils/calendar-supported-range';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { mergeCalendarOverlays } from '@app/features/calendar-team/core/merge';
import { TimeTrackingProvider } from '@app/features/time-tracking/time-tracking-provider';
import { formatLocale, t } from '@app/lib/i18n';
import { TraceFlow, usePending } from '@app/observability/flow';
import { createCalendarOccurrenceQueryRange } from '@queries/calendar/occurrences';
import { Key } from '@solid-primitives/keyed';
import { addDays, eachDayOfInterval } from 'date-fns';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  on,
  onCleanup,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import type {
  AgendaGrouping,
  AgendaItem,
} from '../../primitives/create-agenda-grouping';
import { TaskDueDetails } from '../../task-due-details';
import {
  CalendarSessions,
  type CalendarSessionsHandle,
} from '../calendar-sessions';
import { useCalendarTaskMembership } from '../shared/sidebar-tasks-context';
import { AgendaOccurrence } from './AgendaOccurrence';

/** One bounded source window; stable day containers keep late data from resetting the list. */
export function AgendaWindow(props: {
  anchor: Date;
  index: number;
  weekStartsOn: CalendarWeekStart;
  active: boolean;
  grouping: AgendaGrouping;
}) {
  return (
    <TraceFlow name="calendar.agenda.window">
      <AgendaWindowBody {...props} />
    </TraceFlow>
  );
}

function AgendaWindowBody(props: {
  anchor: Date;
  index: number;
  active: boolean;
  weekStartsOn: CalendarWeekStart;
  grouping: AgendaGrouping;
}) {
  const view = useCalendarView();
  const window = createMemo(() =>
    agendaWindow(props.anchor, props.index, props.weekStartsOn)
  );
  const supported = getCalendarSupportedRange();
  const queryWindow = createMemo(() => clipAgendaWindow(window(), supported));
  const range = createMemo(() => {
    const bounded = queryWindow();
    return bounded
      ? createCalendarOccurrenceQueryRange(bounded.start, bounded.end)
      : undefined;
  });
  const data = useCalendarOccurrenceData({
    range,
    sourceById: view.sourceById,
    sourcesReady: view.sourcesReady,
    isSourceVisible: view.isSourceVisible,
    // Neighbors load once; only the visible window polls and refetches on focus.
    queryOptions: () => ({
      pollWhileSyncing: props.active,
      refetchOnWindowFocus: props.active,
    }),
  });
  const team = useTeamOooEvents({
    range,
    isSourceVisible: view.isSourceVisible,
    refetchOnWindowFocus: () => props.active,
  });
  usePending(
    'calendar.agenda.overlay',
    () => queryWindow() !== undefined && team.isPending()
  );
  const taskMembership = useCalendarTaskMembership();
  const tasks = useCalendarTaskFlags({
    range: queryWindow,
    surface: () => 'agenda',
    isActive: () => true,
    extraTaskIds: taskMembership?.extraTaskIds,
    onOpen: () => {
      view.closeEventDetails();
      sessions()?.closeDetails();
    },
  });
  const failed = () =>
    data.occurrencesQuery.isError || team.isError() || tasks.failed();
  const sessionsEnabled = useCalendarSessionsFlag();
  const [sessions, setSessions] = createSignal<CalendarSessionsHandle>();
  createEffect(
    on(
      () =>
        [view.selectedEventKey(), sessions()?.binding.selectedBlockId] as const,
      ([event, session]) => {
        if (event || session) tasks.close();
      }
    )
  );
  const visibleEvents = createMemo((): AgendaItem[] => [
    ...mergeCalendarOverlays(data.visibleEvents(), team.events()),
    ...tasks.tasks().flatMap((task) => {
      const item = taskDayItem(task);
      return item ? [item] : [];
    }),
    ...(sessions()?.binding.blocks.map(sessionDayItem) ?? []),
  ]);
  const days = createMemo(() =>
    eachDayOfInterval({ start: window().start, end: addDays(window().end, -1) })
  );
  const grouped = createMemo(() =>
    groupAgendaDays(
      agendaEventsByDay(visibleEvents(), window().start),
      new Date(),
      (previous, next) =>
        (previous >= supported.start && previous < supported.end) ===
        (next >= supported.start && next < supported.end)
    )
  );
  const grouping = props.grouping;
  onCleanup(
    grouping.register(props.index, () => ({
      groups: grouped(),
      complete:
        !data.isLoading() &&
        !team.isPending() &&
        !tasks.pending() &&
        !failed() &&
        queryWindow()?.start.getTime() === window().start.getTime() &&
        queryWindow()?.end.getTime() === window().end.getTime(),
    }))
  );

  return (
    <section
      data-agenda-window={props.index}
      aria-label={t('calendar.agendaStarting', {
        date: window().start.toLocaleDateString(formatLocale()),
      })}
    >
      <Show when={tasks.selected()}>
        {(initialSelection) => {
          const selection = createMemo(
            (last: CalendarTaskSelection) => tasks.selected() ?? last,
            untrack(initialSelection)
          );
          const task = createMemo(
            (last: CalendarTaskItem) => tasks.selectedTask() ?? last,
            selection().task
          );
          return (
            <TaskDueDetails
              selection={selection()}
              task={task()}
              surface="agenda"
              overdue={tasks.isOverdue(task())}
              onClose={tasks.close}
            />
          );
        }}
      </Show>
      <Show when={sessionsEnabled()}>
        <TimeTrackingProvider>
          <CalendarSessions
            range={queryWindow}
            isActive={() => true}
            surface="agenda"
            timeFormat={() => view.displaySettings.timeFormat}
            onHandle={setSessions}
          />
        </TimeTrackingProvider>
      </Show>
      <For each={days()}>
        {(day) => {
          const group = () =>
            grouping
              .groups(props.index)
              .find((item) => item.start.getTime() === day.getTime());
          const supportedDay = day >= supported.start && day < supported.end;
          return (
            <section
              data-agenda-day={day.getTime()}
              data-agenda-group-end={group()?.end.getTime()}
            >
              <Show when={group()}>
                {(entry) => (
                  <div class="mb-6">
                    <AgendaDayHeader date={entry().start} end={entry().end} />
                    <Switch
                      fallback={
                        <div class="flex max-w-2xl gap-3 px-5">
                          <span class="w-16 shrink-0" aria-hidden="true" />
                          <p class="flex min-h-12 items-center px-1 text-xs text-ink-extra-muted">
                            {t('calendar.agendaNoEvents')}
                          </p>
                        </div>
                      }
                    >
                      <Match when={!supportedDay}>
                        <p class="min-h-12 px-5 py-3 text-sm text-ink-muted">
                          {t('calendar.agendaOutOfRange')}
                        </p>
                      </Match>
                      <Match
                        when={
                          data.isLoading() ||
                          ((team.isPending() || tasks.pending()) &&
                            !entry().events.length &&
                            !failed())
                        }
                      >
                        <AgendaSkeletonRows />
                      </Match>
                      <Match when={entry().events.length > 0 || failed()}>
                        <Key each={entry().events} by="id">
                          {(item) => (
                            <AgendaItemRow
                              item={item()}
                              tasks={tasks}
                              sessions={sessions()}
                            />
                          )}
                        </Key>
                        <Show when={failed()}>
                          <p
                            role="alert"
                            class="px-5 py-2 text-xs text-failure"
                          >
                            {t('calendar.agendaLoadError')}
                          </p>
                        </Show>
                      </Match>
                    </Switch>
                  </div>
                )}
              </Show>
            </section>
          );
        }}
      </For>
    </section>
  );
}

function AgendaItemRow(props: {
  item: AgendaItem;
  tasks: CalendarTaskFlags;
  sessions: CalendarSessionsHandle | undefined;
}) {
  const view = useCalendarView();
  const due = () =>
    isTaskDayItem<CalendarTaskItem>(props.item) ? props.item : undefined;
  const session = () => (isSessionDayItem(props.item) ? props.item : undefined);
  const occurrence = () =>
    isTaskDayItem(props.item) || isSessionDayItem(props.item)
      ? undefined
      : props.item;
  return (
    <Switch>
      <Match when={due()}>
        {(due) => (
          <AgendaTaskRow
            task={due().task}
            timeFormat={view.displaySettings.timeFormat}
            overdue={props.tasks.isOverdue(due().task)}
            canComplete={props.tasks.canComplete(due().task)}
            onComplete={() => props.tasks.complete(due().task)}
            onOpen={() => props.tasks.open(due().task)}
          />
        )}
      </Match>
      <Match when={session()}>
        {(session) => (
          <Show when={props.sessions?.binding}>
            {(binding) => (
              <AgendaSessionRow
                block={session().block}
                timeFormat={view.displaySettings.timeFormat}
                canComplete={binding().canComplete(session().id)}
                onComplete={() => binding().complete(session().id)}
                timerSeconds={binding().timerSeconds(session().id)}
                onSelect={(row) => binding().select(session().id, row)}
              />
            )}
          </Show>
        )}
      </Match>
      <Match when={occurrence()}>
        {(occurrence) => <AgendaOccurrence event={occurrence()} />}
      </Match>
    </Switch>
  );
}
