import { t } from '@app/lib/i18n';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import type { TaskStatus } from '@property/utils/task-status';
import { cn } from '@ui/utils/classname';

/**
 * A task's status glyph as its checkbox: pressing it completes the task.
 * Its press never reaches the row or chip around it, which open the task;
 * nor do Enter and Space, which a grid chip's own key handler takes as a
 * click and cancels before the button can act on them.
 */
export function TaskCheck(props: {
  title: string;
  status?: TaskStatus;
  completed: boolean;
  canComplete: boolean;
  onComplete: () => void;
  class?: string;
}) {
  const stop = (event: Event) => event.stopPropagation();
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={props.completed}
      aria-disabled={!props.canComplete || undefined}
      aria-label={
        props.completed
          ? t('calendar.taskCompleted', { title: props.title })
          : t('calendar.completeTask', { title: props.title })
      }
      data-calendar-task-check=""
      class={cn(
        'relative flex shrink-0 items-center justify-center rounded-full outline-none focus-visible:outline-2 focus-visible:outline-accent touch:before:absolute touch:before:-inset-3 touch:before:content-[""]',
        props.canComplete && 'not-touch:hover:bg-hover',
        props.class
      )}
      on:pointerdown={stop}
      on:mousedown={stop}
      on:keydown={(event) => {
        if (event.key === 'Enter' || event.key === ' ') stop(event);
      }}
      on:click={(event) => {
        event.stopPropagation();
        event.preventDefault();
        if (props.canComplete) props.onComplete();
      }}
    >
      <TaskStatusIcon
        status={props.status}
        completed={props.completed}
        decorative
        class="size-full"
      />
    </button>
  );
}
