import { t } from '@app/lib/i18n';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { fireAndForget } from '@core/util/fireAndForget';
import MagnifyingGlass from '@icon/system/regular/magnifying-glass.svg';
import {
  Button,
  CommandMenuList,
  createCommandListController,
  InputGroup,
  Skeleton,
} from '@ui';
import { createUniqueId, Match, onMount, Show, Switch } from 'solid-js';
import type { CalendarTaskItem } from '../../utils/calendar-task-entity';
import type { TaskSidebarListSource } from './TaskSidebarList';

/** Immediate selection, using the same keyboard controller as the calendar's Task tab. */
export function SidebarTaskPicker(props: {
  source: TaskSidebarListSource;
  query: string;
  onQueryChange: (query: string) => void;
  onPick: (task: CalendarTaskItem) => void;
  onClose: () => void;
}) {
  const id = createUniqueId();
  let input: HTMLInputElement | undefined;
  const list = createCommandListController({
    items: props.source.tasks,
    onSelect: props.onPick,
  });
  onMount(() => input?.focus({ preventScroll: true }));
  return (
    <div class="flex min-h-0 flex-col gap-1 p-2">
      <InputGroup variant="value">
        <InputGroup.Addon>
          <MagnifyingGlass class="size-4" />
        </InputGroup.Addon>
        <InputGroup.Input
          ref={input}
          type="text"
          role="combobox"
          aria-label={t('calendar.searchSidebarTasks')}
          placeholder={t('calendar.searchSidebarTasks')}
          aria-expanded="true"
          aria-controls={id}
          aria-activedescendant={
            list.selectedItem() ? `${id}-${list.selectedIndex()}` : undefined
          }
          value={props.query}
          onInput={(event) => {
            props.onQueryChange(event.currentTarget.value);
            list.setSelectedIndex(0);
          }}
          onKeyDown={(event) => {
            if (event.isComposing || event.keyCode === 229) return;
            if (
              ['ArrowDown', 'ArrowUp', 'Enter', 'Escape'].includes(event.key)
            ) {
              event.preventDefault();
              event.stopPropagation();
            }
            if (event.key === 'ArrowDown') list.selectNext();
            if (event.key === 'ArrowUp') list.selectPrevious();
            if (event.key === 'Enter' && !props.source.loading())
              list.selectSelected();
            if (event.key === 'Escape') props.onClose();
          }}
        />
      </InputGroup>
      <Switch>
        <Match when={props.source.loading()}>
          <Skeleton.Root
            label={t('calendar.loadingTasks')}
            class="flex flex-col gap-3 p-2"
          >
            <Skeleton.Line width={180} />
            <Skeleton.Line width={140} />
            <Skeleton.Line width={160} />
          </Skeleton.Root>
        </Match>
        <Match when={props.source.error() && props.source.tasks().length === 0}>
          <Button
            variant="ghost"
            size="xs"
            onClick={() =>
              fireAndForget(props.source.refetch(), 'calendar.tasks.picker')
            }
          >
            {t('calendar.taskListRetry')}
          </Button>
        </Match>
        <Match
          when={
            props.query.trim() &&
            props.source.tasks().length === 0 &&
            !props.source.hasMore()
          }
        >
          <span class="p-2 text-sm text-ink-muted">
            {t('calendar.noSidebarTaskMatches')}
          </span>
        </Match>
        <Match when={props.source.tasks().length > 0}>
          <CommandMenuList
            id={id}
            items={props.source.tasks()}
            selectedIndex={list.selectedIndex()}
            scrollSelectedIntoView={list.shouldScrollSelectedIntoView()}
            itemId={(_, index) => `${id}-${index}`}
            onItemMouseMove={list.setSelectedIndexFromPointer}
            onSelect={props.onPick}
            class="max-h-72 overflow-y-auto p-0"
          >
            {(task) => (
              <>
                <TaskStatusIcon
                  statusId={task.statusId}
                  completed={task.completed}
                  decorative
                  class="size-4 shrink-0"
                />
                <span class="min-w-0 flex-1 whitespace-normal break-words">
                  {task.title || t('calendar.taskListUntitledTask')}
                </span>
              </>
            )}
          </CommandMenuList>
        </Match>
      </Switch>
      <Show when={props.source.hasMore()}>
        <Button
          variant="ghost"
          size="xs"
          disabled={props.source.loadingMore()}
          onClick={() =>
            fireAndForget(props.source.loadMore(), 'calendar.tasks.picker')
          }
        >
          {t('common.showMore')}
        </Button>
      </Show>
    </div>
  );
}
