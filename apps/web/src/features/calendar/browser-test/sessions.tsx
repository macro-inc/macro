import '@fontsource-variable/inter';
import '../../../index.css';
import { SessionDetailsOverlay } from '@app/features/calendar-view/session-details';
import { TaskDragSource } from '@app/features/calendar-view/views/shared/task-drag-source';
import { TaskDropQuestion } from '@app/features/calendar-view/views/task-drop-question';
import { planReasonText } from '@app/features/time-tracking/components/plan-text';
import { formatLength } from '@app/features/time-tracking/core/format-length';
import { planSpanRefusal } from '@app/features/time-tracking/core/plan-phrase';
import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  type CalendarOccurrenceQueryRange,
  createCalendarOccurrenceQueryRange,
} from '@queries/calendar/occurrences';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button } from '@ui';
import { differenceInMinutes, startOfDay } from 'date-fns';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import {
  CalendarGrid,
  type CalendarGridTaskDrops,
  type CalendarGridTaskDues,
  type CalendarGridTaskSessions,
} from '../components/CalendarGrid';
import { SessionDetails } from '../components/sessions/SessionDetails';
import { SidebarTaskPicker } from '../components/tasks/SidebarTaskPicker';
import { TaskSidebarRow } from '../components/tasks/TaskSidebarRow';
import {
  blockSpans,
  type CalendarSessionSpan,
  calendarSessionBlocks,
  plannedTaskIds,
  sessionOfBlockId,
} from '../core/calendar-session';
import type { CalendarTask } from '../core/calendar-task';
import { useCalendarOccurrenceData } from '../hooks/use-calendar-occurrence-data';
import type { CalendarGridPeriodView } from '../types';
import { calendarTaskOf } from '../utils/calendar-task-entity';
import { formatEventScheduleInEnglish } from '../utils/event-schedule';

const params = new URLSearchParams(location.search);
const light = params.get('theme') !== 'dark';
const theme = light ? macroLightTheme : macroDarkTheme;
for (const [token, value] of Object.entries(theme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = String(light);
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const VIEWS: Record<string, CalendarGridPeriodView> = {
  day: 'timeGridDay',
  month: 'dayGridMonth',
  week: 'timeGridWeek',
};
const VIEW = VIEWS[params.get('view') ?? 'week'] ?? 'timeGridWeek';
/** `?timer` runs the timer on the task of the block that spans noon. */
const TIMER = params.has('timer');
/** `?planFails` refuses every plan a drop sends, as the server can. */
const PLAN_FAILS = params.has('planFails');
const HOLD_TASK_READS = params.has('holdTaskReads');
const TIMER_SECONDS = 754;

type Task = CalendarTask & { canceled: boolean };
type Span = Omit<CalendarSessionSpan<Task>, 'task'>;

/** What the page did, for the test to read. */
const record: Record<string, unknown[]> = {};
const note = (kind: string, value: unknown) => {
  record[kind] ??= [];
  record[kind].push(value);
};
Object.assign(window, { __sessions: record });
const pendingTaskReads: (() => void)[] = [];
Object.assign(window, {
  __releaseTaskRead: () => pendingTaskReads.shift()?.(),
});

const at = (date: number, hour: number, minute = 0) =>
  new Date(2030, 0, date, hour, minute);

const TASKS: Task[] = [
  ['task-proposal', 'Write the proposal'],
  ['task-budget', 'Review the budget'],
  ['task-login', 'Fix the login bug'],
  ['task-printer', 'Call the printer'],
  ['task-offsite', 'Plan the offsite'],
].map(([id, title]) => ({
  id,
  title,
  // Calling the printer is due on Friday 4 January, a whole day.
  due: id === 'task-printer' ? new Date(2030, 0, 4) : undefined,
  timed: false,
  completed: false,
  canceled: false,
}));

/**
 * Planned and logged time on tasks over the week of 2 January 2030, beside
 * the calendar's own events, with a Tasks list to drag from. Sessions live in
 * memory: planning, moving, copying, completing, logging and removing change
 * them as the server would, and each is noted in `window.__sessions`. A task
 * dropped from the list asks the real question, and its due date moves its
 * flag. `?view=day|week|month`, `?theme=dark`, `?timer`, `?planFails`.
 */
function Fixture() {
  const [state, setState] = createStore({
    tasks: Object.fromEntries(TASKS.map((task) => [task.id, task])),
    planned: [
      {
        id: 's-proposal',
        taskId: 'task-proposal',
        start: at(2, 14),
        end: at(2, 15),
      },
      {
        id: 's-budget',
        taskId: 'task-budget',
        start: at(2, 9),
        end: at(2, 10),
      },
      {
        id: 's-login',
        taskId: 'task-login',
        start: at(2, 11, 30),
        end: at(2, 12, 30),
      },
      {
        id: 's-printer',
        taskId: 'task-printer',
        start: at(3, 11),
        end: at(3, 11, 15),
      },
      {
        id: 's-proposal-2',
        taskId: 'task-proposal',
        start: at(3, 10, 30),
        end: at(3, 12),
      },
    ] as Span[],
    logged: [
      {
        id: 'e-login',
        taskId: 'task-login',
        start: at(2, 10),
        end: at(2, 10, 45),
      },
    ] as Span[],
  });
  let created = 0;
  const now = () => new Date();
  const withTask = (span: Span) => ({
    ...span,
    task: state.tasks[span.taskId],
  });
  const blocks = createMemo(() =>
    calendarSessionBlocks(
      state.planned.map(withTask),
      state.logged.map(withTask),
      now()
    )
  );
  const byId = createMemo(
    () => new Map(blocks().map((block) => [block.blockId, block]))
  );
  const [selected, setSelected] = createSignal<{
    blockId: string | undefined;
    anchor: HTMLElement;
  }>();
  const plan = (span: Omit<Span, 'id'>) => {
    created += 1;
    setState('planned', (planned) => [
      ...planned,
      { ...span, id: `s-new-${created}` },
    ]);
  };
  const removePlanned = (id: string) =>
    setState('planned', (planned) => planned.filter((span) => span.id !== id));
  const timerSeconds = (blockId: string) => {
    const block = byId().get(blockId);
    if (!TIMER || !block || block.kind === 'logged') return undefined;
    if (block.taskId !== 'task-login') return undefined;
    return blockSpans(block, Date.now()) ? TIMER_SECONDS : undefined;
  };

  const binding: CalendarGridTaskSessions = {
    get blocks() {
      return blocks();
    },
    canPlan: !params.has('sessionsUnavailable'),
    canComplete: () => true,
    complete: (blockId) => {
      const taskId = byId().get(blockId)?.taskId;
      if (!taskId) return;
      note('completed', taskId);
      setState('tasks', taskId, 'completed', true);
    },
    timerSeconds,
    select: (blockId, anchor) => {
      note('selected', blockId);
      setSelected({ blockId, anchor });
    },
    mounted: (blockId, anchor) => {
      if (selected()?.blockId === blockId) setSelected({ blockId, anchor });
    },
    change: (blockId, change) => {
      const source = sessionOfBlockId(blockId);
      const session = state.planned.find((span) => span.id === source?.id);
      if (source?.kind !== 'planned' || !session) {
        change.revert();
        return;
      }
      const span = { start: change.start, end: change.end };
      note(change.copy ? 'copied' : 'moved', {
        id: session.id,
        start: span.start.toISOString(),
        end: span.end.toISOString(),
      });
      if (change.copy) {
        plan({ taskId: session.taskId, ...span });
        return;
      }
      setState('planned', (planned) =>
        planned.map((each) =>
          each.id === session.id ? { ...each, ...span } : each
        )
      );
    },
  };

  const dues: CalendarGridTaskDues = {
    get tasks() {
      return Object.values(state.tasks).filter((task) => task.due);
    },
    isOverdue: () => false,
    canComplete: () => true,
    complete: (taskId) => setState('tasks', taskId, 'completed', true),
    open: (taskId) => note('opened', taskId),
  };
  const [drops, setDrops] = createSignal<CalendarGridTaskDrops>();

  const [range, setRange] = createSignal<CalendarOccurrenceQueryRange>();
  const data = useCalendarOccurrenceData({ range });
  const planned = createMemo(() => plannedTaskIds(state.planned, now()));
  const [list, setList] = createSignal<HTMLDivElement>();
  const [added, setAdded] = createSignal(!params.has('addTask'));
  const [adding, setAdding] = createSignal(false);
  const [search, setSearch] = createSignal('');
  const taskToAdd = calendarTaskOf({
    id: 'task-offsite',
    name: 'Plan the offsite',
    ownerId: 'viewer',
    type: 'document',
    fileType: 'md',
    subType: { type: 'task', is_completed: false },
    properties: [],
  });
  const close = () =>
    setSelected((current) => current && { ...current, blockId: undefined });

  return (
    <main class="flex h-dvh gap-4 bg-page p-4 text-ink">
      <Show when={!isTouchDevice()}>
        <aside class="w-60 shrink-0">
          <Show when={params.has('addTask')}>
            <Button variant="ghost" onClick={() => setAdding(true)}>
              Add a task
            </Button>
            <Show when={adding()}>
              <SidebarTaskPicker
                source={{
                  tasks: () =>
                    search().trim().length > 0 &&
                    !added() &&
                    taskToAdd.title
                      .toLowerCase()
                      .includes(search().toLowerCase())
                      ? [taskToAdd]
                      : [],
                  loading: () => false,
                  error: () => undefined,
                  hasMore: () => false,
                  loadingMore: () => false,
                  loadMore: async () => {},
                  refetch: async () => {},
                }}
                query={search()}
                onQueryChange={setSearch}
                onPick={() => {
                  setAdded(true);
                  setAdding(false);
                }}
                onClose={() => setAdding(false)}
              />
            </Show>
          </Show>
          <div ref={setList} class="flex flex-col" data-testid="tasks">
            <For
              each={TASKS.filter(
                (task) => task.id !== 'task-offsite' || added()
              )}
            >
              {(task) => (
                <TaskSidebarRow
                  task={state.tasks[task.id]}
                  planned={planned().has(task.id)}
                  canComplete
                  onComplete={() =>
                    setState('tasks', task.id, 'completed', true)
                  }
                  onOpen={() => note('opened', task.id)}
                />
              )}
            </For>
          </div>
          <Show when={list()} keyed>
            {(element) => (
              <TaskDragSource
                element={element}
                titleOf={(id) => state.tasks[id]?.title ?? ''}
              />
            )}
          </Show>
          <TaskDropQuestion
            capabilities={{
              task: async (taskId) => {
                note('readTask', taskId);
                if (HOLD_TASK_READS) {
                  await new Promise<void>((resolve) => {
                    pendingTaskReads.push(resolve);
                  });
                }
                note('readTaskFinished', taskId);
                return state.tasks[taskId];
              },
              plan: async (taskId, span) => {
                note('planned', {
                  taskId,
                  start: span.start.toISOString(),
                  end: span.end.toISOString(),
                });
                if (PLAN_FAILS) return 'Couldn’t plan this time';
                plan({ taskId, ...span });
                return undefined;
              },
              refusal: (span) => {
                const reason = planSpanRefusal(span.start, span.end, now());
                return reason ? planReasonText(reason) : undefined;
              },
              setDue: async (task, at, allDay) => {
                const taskId = task.id;
                note('due', { taskId, at: at.toISOString(), allDay });
                setState('tasks', taskId, {
                  due: allDay ? startOfDay(at) : at,
                  timed: !allDay,
                });
              },
            }}
            timeFormat="12-hour"
            returnFocus={() =>
              document.querySelector<HTMLElement>('.calendar-view-host') ??
              undefined
            }
            onHandle={setDrops}
          />
        </aside>
      </Show>
      <div class="min-w-0 flex-1">
        <CalendarGrid
          initialDate={at(2, 12)}
          events={data.visibleEvents()}
          eventsById={data.eventsById()}
          settings={{
            initialView: VIEW,
            showDayHeaders: true,
            showWeekends: true,
            weekStartsOn: 0,
            timeFormat: '12-hour',
            showAllDaySlot: true,
            useNarrowDayHeaders: false,
            useNarrowEventContent: false,
          }}
          selection={{ color: '#609fe2' }}
          taskDues={dues}
          taskSessions={binding}
          taskDrops={drops()}
          onDatesSet={(info) =>
            setRange(createCalendarOccurrenceQueryRange(info.start, info.end))
          }
        />
      </div>
      <Show when={selected()?.blockId} keyed>
        {(blockId) => (
          <Show when={byId().get(blockId)}>
            {(block) => (
              <SessionDetailsOverlay
                anchor={() => selected()?.anchor}
                title={block().task?.title ?? ''}
                onClose={close}
              >
                <SessionDetails
                  block={block()}
                  when={formatEventScheduleInEnglish(
                    {
                      start: block().start.toISOString(),
                      end: block().end.toISOString(),
                      allDay: false,
                    },
                    '12-hour'
                  )}
                  timerSeconds={timerSeconds(blockId)}
                  timerDisabled={false}
                  startDisabled={false}
                  logLabel={
                    block().kind === 'missed'
                      ? t('calendar.logSession', {
                          length: formatLength(
                            differenceInMinutes(block().end, block().start)
                          ),
                        })
                      : undefined
                  }
                  onOpenTask={() => {
                    note('openedFromBlock', block().taskId);
                    close();
                  }}
                  onStartTimer={() => note('timerStarted', block().taskId)}
                  onStopTimer={() => note('timerStopped', block().taskId)}
                  onLog={() => {
                    const id = sessionOfBlockId(blockId)?.id ?? '';
                    const session = state.planned.find(
                      (span) => span.id === id
                    );
                    note('logged', id);
                    close();
                    if (!session) return;
                    removePlanned(id);
                    setState('logged', (logged) => [
                      ...logged,
                      { ...session, id: `e-${id}` },
                    ]);
                  }}
                  onRemove={() => {
                    const id = sessionOfBlockId(blockId)?.id ?? '';
                    note('removed', id);
                    close();
                    removePlanned(id);
                  }}
                />
              </SessionDetailsOverlay>
            )}
          </Show>
        )}
      </Show>
    </main>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <Fixture />
      </QueryClientProvider>
    ),
    root
  );
