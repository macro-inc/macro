import { createDateBucketBoundariesSignal } from '@app/features/tasks-view/primitives/create-date-bucket-boundaries';
import { formatLocale, t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Key } from '@solid-primitives/keyed';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import { createSignal, For, Match, onCleanup, Show, Switch } from 'solid-js';
import { taskSidebarDueLabel } from '../../core/calendar-task';
import type { CalendarTaskActions } from '../../hooks/use-calendar-task-actions';
import type { CalendarTimeFormat } from '../../types';
import {
  type CalendarTaskItem,
  calendarTaskUrgency,
} from '../../utils/calendar-task-entity';
import { formatCompactCalendarTime } from '../../utils/time-format';
import { TaskSidebarRow } from './TaskSidebarRow';

const INLINE_LIMIT = 5;
const ROW = '[data-calendar-task]';
const CHECK = '[data-calendar-task-check]';

export type { SidebarTaskSource as TaskSidebarListSource } from '../../primitives/create-sidebar-tasks';

import type { SidebarTaskSource as TaskSidebarListSource } from '../../primitives/create-sidebar-tasks';

/**
 * When the row that holds the keyboard leaves the list, the keyboard goes to
 * the row that takes its place, else the one before it, else the list's
 * heading. The rows are read while the leaving row is still in place, and the
 * keyboard moves once the list has redrawn without it. Focus a mouse press
 * left on the row stays where it falls, so a later Space completes nothing
 * the person did not point at.
 */
function keepKeyboardInList(
  list: HTMLElement,
  row: Element,
  heading: () => HTMLElement | undefined
) {
  const rows = Array.from(list.querySelectorAll(ROW));
  const before = rows.slice(0, rows.indexOf(row));
  queueMicrotask(() => {
    const active = document.activeElement;
    if (!list.isConnected || (active && active !== document.body)) return;
    const current = Array.from(list.querySelectorAll(ROW));
    const index = before.filter((earlier) => earlier.isConnected).length;
    const next = current[index] ?? current[index - 1];
    (next?.querySelector<HTMLElement>(CHECK) ?? heading())?.focus();
  });
}

/**
 * Calendar tasks in source order: the first five, and the rest on request.
 * A pressed checkbox reads done at once, and its row leaves when the list lets
 * the task go.
 */
export function TaskSidebarList(props: {
  source: TaskSidebarListSource;
  actions: CalendarTaskActions;
  /** Where the keyboard goes when the last row leaves. */
  heading: () => HTMLElement | undefined;
  timeFormat?: CalendarTimeFormat;
  /** Whether a task has time planned, for the row's mark. */
  planned?: (taskId: string) => boolean;
  /** Compact planned-time label for the row's separate planned mark. */
  plannedLabel?: (taskId: string, now: Date) => string | undefined;
  /** Opens the inline planned-time editor anchored to the row's mark. */
  onEditPlanned?: (task: CalendarTaskItem, anchor: HTMLElement) => void;
  removable?: (taskId: string) => boolean;
  onRemove?: (taskId: string) => void;
  emptyLabel?: string;
  ref?: (element: HTMLDivElement) => void;
}) {
  let list!: HTMLDivElement;
  const calendar = createDateBucketBoundariesSignal();
  // The choice outlives count changes, as the team out-of-office list's does.
  const [expanded, setExpanded] = createSignal(false);
  const tasks = () => props.source.tasks();
  const hiddenCount = () => tasks().length - INLINE_LIMIT;
  const shown = () => (expanded() ? tasks() : tasks().slice(0, INLINE_LIMIT));
  const today = () => {
    calendar();
    return new Date();
  };
  const dueLabel = (task: CalendarTaskItem) =>
    taskSidebarDueLabel(task, today(), formatLocale(), (date) =>
      formatCompactCalendarTime(date, props.timeFormat ?? '12-hour')
    );
  const toggleLabel = () => {
    if (expanded()) return t('common.showLess');
    return t('common.showMore');
  };
  const toggle = (button: HTMLElement) => {
    const opening = !expanded();
    setExpanded(opening);
    if (opening && props.source.hasMore())
      fireAndForget(props.source.loadMore(), 'calendar.tasks');
    button.scrollIntoView({ block: 'nearest' });
  };
  const heading = () => props.heading();

  return (
    <div
      ref={(element) => {
        list = element;
        props.ref?.(element);
      }}
      class="flex min-w-0 flex-col gap-(--sidebar-row-gap)"
    >
      <Switch>
        <Match when={props.source.loading()}>
          {/* The list shows up to INLINE_LIMIT tasks before "more". */}
          <Skeleton.Root
            label={t('calendar.loadingTasks')}
            class="flex flex-col gap-(--sidebar-row-gap)"
          >
            <For each={[144, 112, 128, 96, 120]}>
              {(width) => (
                <div class="flex h-(--sidebar-row-height) min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11">
                  <Skeleton.Circle size={4} />
                  <Skeleton.Line width={width} />
                  <Skeleton.Line size="xs" width={32} class="ml-auto" />
                </div>
              )}
            </For>
          </Skeleton.Root>
        </Match>
        <Match when={props.source.error() && tasks().length === 0}>
          <Button
            variant="ghost"
            size="xs"
            class="self-start"
            onClick={() =>
              fireAndForget(props.source.refetch(), 'calendar.tasks')
            }
          >
            {t('calendar.taskListRetry')}
          </Button>
        </Match>
        <Match when={tasks().length === 0}>
          <span class="px-(--sidebar-item-inset) py-1 text-xs text-ink-muted">
            {props.emptyLabel ?? t('calendar.taskListNoOpenTasks')}
          </span>
        </Match>
        <Match when={tasks().length > 0}>
          <div
            class={cn(
              'flex min-w-0 flex-col gap-(--sidebar-row-gap)',
              expanded() && hiddenCount() > 0 && 'max-h-120 overflow-y-auto'
            )}
          >
            <Key each={shown()} by={(task) => task.id}>
              {(task) => {
                const [completing, setCompleting] = createSignal(false);
                let row!: HTMLDivElement;
                onCleanup(() => {
                  const active = document.activeElement;
                  if (row.contains(active) && active?.matches(':focus-visible'))
                    keepKeyboardInList(list, row, heading);
                });
                return (
                  <TaskSidebarRow
                    ref={(element) => {
                      row = element;
                    }}
                    task={task()}
                    dueLabel={dueLabel(task())}
                    urgency={calendarTaskUrgency(
                      task(),
                      calendar(),
                      Date.now()
                    )}
                    planned={props.planned?.(task().id) ?? false}
                    plannedLabel={props.plannedLabel?.(task().id, today())}
                    canComplete={props.actions.canComplete(task())}
                    completing={completing()}
                    onComplete={() => {
                      setCompleting(true);
                      props.actions.complete(task(), 'sidebar', () =>
                        setCompleting(false)
                      );
                    }}
                    onOpen={() => props.actions.open(task(), 'sidebar')}
                    onEditPlanned={
                      props.onEditPlanned
                        ? (anchor) => props.onEditPlanned?.(task(), anchor)
                        : undefined
                    }
                    onRemove={
                      props.removable?.(task().id)
                        ? () => props.onRemove?.(task().id)
                        : undefined
                    }
                  />
                );
              }}
            </Key>
          </div>
          <Show when={hiddenCount() > 0 || props.source.hasMore()}>
            <div class="flex items-center gap-1">
              <Show when={hiddenCount() > 0}>
                <Button
                  variant="ghost"
                  size="xs"
                  class="scroll-mb-(--sidebar-content-inset)"
                  aria-expanded={expanded()}
                  onClick={(event) => toggle(event.currentTarget)}
                >
                  {toggleLabel()}
                </Button>
              </Show>
              <Show
                when={
                  (expanded() || hiddenCount() <= 0) && props.source.hasMore()
                }
              >
                <Button
                  variant="ghost"
                  size="xs"
                  disabled={props.source.loadingMore()}
                  onClick={() => {
                    setExpanded(true);
                    fireAndForget(props.source.loadMore(), 'calendar.tasks');
                  }}
                >
                  {t('common.showMore')}
                </Button>
              </Show>
            </div>
          </Show>
        </Match>
      </Switch>
      <Show
        when={
          tasks().length === 0 &&
          props.source.hasMore() &&
          !props.source.loading()
        }
      >
        <Button
          variant="ghost"
          size="xs"
          disabled={props.source.loadingMore()}
          onClick={() =>
            fireAndForget(props.source.loadMore(), 'calendar.tasks')
          }
        >
          {t('common.showMore')}
        </Button>
      </Show>
    </div>
  );
}
