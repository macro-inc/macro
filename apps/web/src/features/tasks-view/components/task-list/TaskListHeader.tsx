import {
  ListColumnHeader,
  type ListColumnHeaderProps,
} from '@app/components/list/ListColumnHeader';
import type { SortSelection } from '@app/features/soup';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { Tooltip } from '@ui';
import { cn } from '@ui/utils/classname';
import { For } from 'solid-js';
import { match } from 'ts-pattern';
import { searchKeepsTaskSort } from '../../constants';
import type {
  TaskBuiltinColumnId,
  TaskListColumn,
} from '../../core/task-columns';
import { useTasksView } from '../../tasks-view-context';
import type { TaskSortId } from '../../types';
import { type TaskColumnHeader, taskColumnHeader } from './task-column-cells';
import { taskColumnCssName, taskListGridTemplate } from './task-grid-template';

type SortableHeaderProps = Omit<
  ListColumnHeaderProps,
  'onClick' | 'active' | 'reversed'
> & {
  sortId?: TaskSortId;
  reverseSortId?: TaskSortId;
};

const SEARCH_SORT: SortSelection<TaskSortId> = { id: 'updated_at' };
function SortableHeader(props: SortableHeaderProps) {
  const { state, source, setPrimarySort } = useTasksView();
  const searching = () => Boolean(state.search.trim());
  // A search keeps the service's order, or reruns the list's query, which
  // keeps every sort but a date sort.
  const sortsSearch = (id: TaskSortId) =>
    source.sortsSearchResults && searchKeepsTaskSort(id);
  const shownSort = () => {
    const selected = state.sort[0];
    if (!searching()) return selected;
    return selected && sortsSearch(selected.id) ? selected : SEARCH_SORT;
  };
  const sortable = () =>
    props.sortId !== undefined && (!searching() || sortsSearch(props.sortId));
  const active = () => {
    const id = shownSort()?.id;
    return (
      id !== undefined && (id === props.sortId || id === props.reverseSortId)
    );
  };
  const reversed = () =>
    active() &&
    (shownSort()?.id === props.reverseSortId || shownSort()?.reversed === true);
  const sort = () => {
    if (!props.sortId) return;
    // Shown in place of a sort the search doesn't keep, it turns from what it shows.
    const shown = shownSort();
    if (shown?.id === props.sortId && state.sort[0]?.id !== props.sortId) {
      setPrimarySort(props.sortId, !shown.reversed);
      return;
    }
    if (props.reverseSortId && state.sort[0]?.id === props.sortId) {
      setPrimarySort(props.reverseSortId);
      return;
    }
    setPrimarySort(props.sortId);
  };
  return (
    <ListColumnHeader
      {...props}
      active={active()}
      reversed={reversed()}
      onClick={sortable() ? sort : undefined}
    />
  );
}

/** A header that is an icon at every width, with its label in a tooltip. */
function IconHeader(props: {
  label: string;
  area: string;
  header: Extract<TaskColumnHeader, { kind: 'icon' }>;
}) {
  return (
    <span
      role="columnheader"
      aria-label={props.label}
      data-column={props.area}
      class={cn(props.header.class, 'ms-2 flex items-center justify-end')}
      style={{ 'grid-area': props.area }}
    >
      <Tooltip label={props.label} as="span" tabIndex={0}>
        <props.header.icon class="size-4" role="img" aria-label={props.label} />
      </Tooltip>
    </span>
  );
}

export function TaskListHeader(props: {
  columns: readonly TaskListColumn[];
  /** A person chose the columns: each takes its width from the list root. */
  tableMode: boolean;
  /** Called with a header's width, for the columns it names. An icon header reports none. */
  onColumnWidthChange?: Partial<
    Record<TaskBuiltinColumnId, (width: number) => void>
  >;
}) {
  const startDateEnabled = useStartDateEnabled();
  return (
    <div
      role="row"
      class={cn(
        'task-grid-row task-grid-icon-creator grid h-10 w-full shrink-0 items-center gap-2 px-3 text-xs font-medium text-ink-extra-muted',
        startDateEnabled() && 'task-grid-dates'
      )}
      style={taskListGridTemplate(props.columns, { table: props.tableMode })}
    >
      <span
        role="columnheader"
        data-column="indicator"
        style={{ 'grid-area': 'indicator' }}
      />
      <SortableHeader
        label="Task"
        area="content"
        column="content"
        sortId="title"
      />
      <For each={props.columns}>
        {(column) =>
          match(taskColumnHeader(column))
            .with({ kind: 'label' }, (header) => (
              <SortableHeader
                label={column.label}
                area={taskColumnCssName(column.id)}
                column={column.id}
                sortId={header.sortId}
                reverseSortId={header.reverseSortId}
                class={header.class}
                align={header.align}
                narrowIcon={
                  header.narrowIcon && <header.narrowIcon class="size-4" />
                }
                onWidthChange={
                  column.kind === 'builtin'
                    ? props.onColumnWidthChange?.[column.id]
                    : undefined
                }
              />
            ))
            .with({ kind: 'icon' }, (header) => (
              <IconHeader
                label={column.label}
                area={column.id}
                header={header}
              />
            ))
            .exhaustive()
        }
      </For>
    </div>
  );
}
