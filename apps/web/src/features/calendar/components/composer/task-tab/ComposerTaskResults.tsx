import { t } from '@app/lib/i18n';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { CommandMenuList } from '@ui';
import { type JSX, Show } from 'solid-js';
import type { CalendarTask } from '../../../core/calendar-task';

/**
 * The tasks a slot can be planned for: the status glyph, the title and the
 * bare due day, as the side panel's Tasks list shows them.
 */
export function ComposerTaskResults<T extends CalendarTask>(props: {
  id: string;
  tasks: readonly T[];
  selectedIndex: number;
  scrollSelectedIntoView: boolean;
  dueLabel: (due: Date) => string;
  disabled: boolean;
  onSelect: (task: T, index: number) => void;
  onPointerSelect: (index: number) => void;
}): JSX.Element {
  return (
    <CommandMenuList
      id={props.id}
      items={props.tasks}
      selectedIndex={props.selectedIndex}
      scrollSelectedIntoView={props.scrollSelectedIntoView}
      itemId={(_, index) => `${props.id}-${index}`}
      itemDisabled={() => props.disabled}
      onItemMouseMove={(index) => props.onPointerSelect(index)}
      onSelect={(task, index) => props.onSelect(task, index)}
      class="min-h-0 flex-1 max-h-none p-0"
    >
      {(task) => (
        <div class="flex min-w-0 flex-1 items-center gap-2">
          <TaskStatusIcon
            statusId={task.statusId}
            completed={task.completed}
            decorative
            class="size-4 shrink-0"
          />
          <span class="min-w-0 flex-1 truncate">
            {task.title || t('calendar.composerUntitledTask')}
          </span>
          <Show when={task.due}>
            {(due) => (
              <span class="shrink-0 text-xs text-ink-muted">
                {props.dueLabel(due())}
              </span>
            )}
          </Show>
        </div>
      )}
    </CommandMenuList>
  );
}
