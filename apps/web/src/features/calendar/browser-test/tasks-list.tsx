import '@fontsource-variable/inter';
import '../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { Accessor } from 'solid-js';
import { createMemo, createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { AddSidebarTask } from '../../calendar-view/views/add-sidebar-task';
import { AddSidebarTaskSheet } from '../../calendar-view/views/mobile/add-sidebar-task';
import { SidebarTasksContext } from '../../calendar-view/views/shared/sidebar-tasks-context';
import { TaskSidebarList } from '../components/tasks/TaskSidebarList';
import type { CalendarTaskActions } from '../hooks/use-calendar-task-actions';
import { createSidebarTaskPreferences } from '../primitives/create-sidebar-task-preferences';
import {
  createSidebarTasks,
  type SidebarTaskQuery,
} from '../primitives/create-sidebar-tasks';
import {
  type CalendarTaskItem,
  calendarTaskOf,
} from '../utils/calendar-task-entity';

declare global {
  interface Window {
    tasksFixture: {
      /** Drops every pressed task from the list, as the cache does once the write shows. */
      land: () => void;
      /** Refuses every pressed completion, as a failed write does. */
      refuse: () => void;
    };
  }
}
document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme('Macro Light');

const TITLES = ['Send the invoice', 'Book the venue', 'Pay the deposit'];
const params = new URLSearchParams(location.search);
const count = Number(params.get('tasks') ?? TITLES.length);
// `untitled` adds a task with no name; `failed` makes the list's read fail.
const titles = [
  ...TITLES.slice(0, count),
  ...(params.has('untitled') ? [''] : []),
];
const failed = params.has('failed');

const openTask = (title: string, index: number): CalendarTaskItem =>
  calendarTaskOf({
    id: `task-${index}`,
    name: title,
    ownerId: 'viewer',
    type: 'document',
    fileType: 'md',
    subType: { type: 'task', is_completed: false },
    properties: [],
  });

const [tasks, setTasks] = createSignal(titles.map(openTask));
let pressed: { id: string; onRefused?: () => void }[] = [];

const actions: CalendarTaskActions = {
  open: () => {},
  canComplete: (task) => !task.completed,
  complete: (task, _surface, onRefused) => {
    pressed.push({ id: task.id, onRefused });
  },
};

window.tasksFixture = {
  land: () => {
    const ids = pressed.map((entry) => entry.id);
    pressed = [];
    setTasks((list) => list.filter((task) => !ids.includes(task.id)));
  },
  refuse: () => {
    for (const entry of pressed) entry.onRefused?.();
    pressed = [];
  },
};

/**
 * The calendar's Tasks list over a list the test holds: a pressed checkbox's
 * write lands or is refused only when the test says so.
 */
function Fixture() {
  let heading: HTMLButtonElement | undefined;
  return (
    <main class="w-72 bg-page p-4 text-ink">
      <button ref={heading} type="button" class="pb-2 text-sm font-medium">
        Tasks
      </button>
      <TaskSidebarList
        source={{
          tasks,
          loading: () => false,
          error: () => (failed ? new Error('offline') : undefined),
          hasMore: () => false,
          loadingMore: () => false,
          loadMore: () => Promise.resolve(),
          refetch: () => Promise.resolve(),
        }}
        actions={actions}
        heading={() => heading}
      />
    </main>
  );
}

function SidebarFixture() {
  const initial = Array.from({ length: 28 }, (_, index) => ({
    ...openTask(
      index < 7 ? `Dated task ${index + 1}` : `Open task ${index + 1}`,
      index
    ),
    due: index < 7 ? new Date(2030, 0, index + 1) : undefined,
    completed: index === 24,
    canceled: index === 23,
  }));
  const [all, setAll] = createSignal(initial);
  const preferences = createSidebarTaskPreferences(() => 'fixture-viewer');
  const plannedIds = () => ['task-8'];
  const createSource = (options: Accessor<SidebarTaskQuery>) => {
    const [pages, setPages] = createSignal(1);
    const limit = () => pages() * (options().pageSize ?? 20);
    const matches = createMemo(() => {
      const filter = options();
      return all()
        .filter(
          (task) =>
            !task.completed &&
            !task.canceled &&
            (!filter.ids || filter.ids.includes(task.id)) &&
            (!filter.dueDate ||
              !('hasDate' in filter.dueDate) ||
              !!task.due === filter.dueDate.hasDate)
        )
        .sort(
          (a, b) =>
            (a.due?.getTime() ?? Infinity) - (b.due?.getTime() ?? Infinity)
        );
    });
    return {
      tasks: () => matches().slice(0, limit()),
      loading: () => false,
      error: () => undefined,
      hasMore: () => matches().length > limit(),
      loadingMore: () => false,
      loadMore: async () => {
        setPages((value) => value + 1);
      },
      refetch: async () => {},
    };
  };
  const state = createSidebarTasks(preferences, plannedIds, createSource);
  const planning = () => ({
    ids: plannedIds,
    isPlanned: (id: string) => plannedIds().includes(id),
    canPlan: true,
  });
  let heading: HTMLButtonElement | undefined;
  const complete = (id: string) =>
    setAll((tasks) =>
      tasks.map((task) =>
        task.id === id ? { ...task, completed: true } : task
      )
    );
  return (
    <SidebarTasksContext.Provider
      value={{
        ...state,
        planning,
        search: (text) => {
          const source = createSource(() => ({ dueDate: { hasDate: false } }));
          const recents = () =>
            params.has('noRecents')
              ? []
              : [24, 23, 8, 0, 18, 10, 26, 14, 20, 22, 9, 15, 13, 27].flatMap(
                  (index) =>
                    all().find((task) => task.id === `task-${index}`) ?? []
                );
          return {
            ...source,
            hasMore: () => false,
            tasks: () =>
              (text().trim() ? all() : recents()).filter(
                (task) =>
                  !task.completed &&
                  !task.canceled &&
                  (!text().trim() ||
                    (!task.due &&
                      task.title.toLowerCase().includes(text().toLowerCase())))
              ),
          };
        },
      }}
    >
      <main class="w-80 bg-page p-4 text-ink">
        <Show
          when={params.has('phone')}
          fallback={
            <div class="flex items-center justify-between">
              <button ref={heading} type="button">
                Tasks
              </button>
              <AddSidebarTask onAdded={() => {}} />
            </div>
          }
        >
          <AddSidebarTaskSheet
            ref={(element) => {
              heading = element;
            }}
          />
        </Show>
        <TaskSidebarList
          source={state.source}
          actions={{
            open: () => {},
            canComplete: () => true,
            complete: (task) => complete(task.id),
          }}
          heading={() => heading}
          planned={(id) => plannedIds().includes(id)}
          removable={(id) =>
            preferences.ids().includes(id) &&
            !state.source.tasks().find((task) => task.id === id)?.due &&
            !plannedIds().includes(id)
          }
          onRemove={state.remove}
          emptyLabel="No tasks in this list"
        />
        <button
          type="button"
          onClick={() => setAll((tasks) => tasks.toReversed())}
        >
          Refresh task data
        </button>
      </main>
    </SidebarTasksContext.Provider>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (params.has('sidebar') ? <SidebarFixture /> : <Fixture />),
    root
  );
