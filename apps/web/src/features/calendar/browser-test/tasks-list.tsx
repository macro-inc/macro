import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { TaskSidebarList } from '../components/tasks/TaskSidebarList';
import type { CalendarTaskActions } from '../hooks/use-calendar-task-actions';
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

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
