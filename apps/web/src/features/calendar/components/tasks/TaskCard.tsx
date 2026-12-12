import { t } from '@app/lib/i18n';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button } from '@ui';
import { type ParentProps, Show } from 'solid-js';
import type { CalendarTask } from '../../core/calendar-task';
import { TaskCheck } from './TaskCheck';

/** Shared identity for a task deadline and its planned time. */
export function TaskCardHeader(props: {
  heading: string;
  task?: CalendarTask;
  canComplete?: boolean;
  onComplete?: () => void;
  onOpen: () => void;
  onClose?: () => void;
}) {
  const title = () => props.task?.title || t('calendar.untitledTask');
  return (
    <div class="flex min-w-0 flex-col gap-2">
      <div class="flex items-center justify-between gap-2">
        <span class="text-xs text-ink-subtle">{props.heading}</span>
        <Show when={props.onClose}>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t('common.close')}
            onClick={() => props.onClose?.()}
          >
            <XIcon class="size-3.5" />
          </Button>
        </Show>
      </div>
      <div class="flex min-w-0 items-start gap-2">
        <Show when={props.task}>
          {(task) => (
            <TaskCheck
              title={title()}
              status={task().status}
              completed={task().completed}
              canComplete={props.canComplete ?? false}
              onComplete={() => props.onComplete?.()}
              class="mt-0.5 size-4 touch:mt-1 touch:size-5"
            />
          )}
        </Show>
        <Show
          when={props.task}
          fallback={<span class="text-sm text-ink">{title()}</span>}
        >
          {(task) => (
            <a
              href={`/app/task/${task().id}`}
              class="min-w-0 flex-1 text-sm font-medium text-ink wrap-anywhere touch:text-base"
              onClick={(event) => {
                event.preventDefault();
                props.onOpen();
              }}
            >
              {title()}{' '}
              <ArrowUpRightIcon
                aria-hidden="true"
                class="inline size-3.5 text-ink-muted"
              />
            </a>
          )}
        </Show>
      </div>
    </div>
  );
}

export function TaskCardField(props: ParentProps<{ label: string }>) {
  return (
    <div class="grid min-h-10 grid-cols-[4.25rem_minmax(0,1fr)] items-center gap-2 touch:min-h-13">
      <span class="text-xs text-ink-subtle">{props.label}</span>
      <div class="flex min-w-0 flex-wrap items-center gap-2 text-sm touch:text-base">
        {props.children}
      </div>
    </div>
  );
}
