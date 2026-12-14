import { t } from '@app/lib/i18n';
import {
  ContextMenuContent,
  MENU_ITEM_CLASS,
  MenuItem,
  MenuSeparator,
  SubTrigger,
} from '@core/component/ContextMenu';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import AddColumnIcon from '@icon/system/regular/columns-plus-right.svg';
import HideIcon from '@icon/system/regular/eye-slash.svg';
import SortAscendingIcon from '@icon/system/regular/sort-ascending.svg';
import SortDescendingIcon from '@icon/system/regular/sort-descending.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  onCleanup,
  type ParentProps,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { TaskListColumn } from '../../core/task-columns';
import type { TaskColumns } from '../../primitives/create-task-columns';
import { taskColumnIcon } from './task-column-icons';

export type TaskColumnSortDirection = 'asc' | 'desc';

/** How one header sorts the list, for a column that can sort. */
export type TaskColumnSort = {
  /** The direction the list is sorted by this column in, if it is. */
  direction: Accessor<TaskColumnSortDirection | undefined>;
  setDirection: (direction: TaskColumnSortDirection) => void;
};

/** A sort direction of the header menu; the chosen one shows a check. */
function SortDirectionItem(props: {
  value: TaskColumnSortDirection;
  text: string;
}) {
  return (
    <ContextMenu.RadioItem
      class={MENU_ITEM_CLASS}
      value={props.value}
      closeOnSelect
    >
      <Dynamic
        component={
          props.value === 'asc' ? SortAscendingIcon : SortDescendingIcon
        }
        class="size-4 shrink-0 text-ink-muted"
      />
      <span class="flex-1 truncate pr-[2em]">{props.text}</span>
      <ContextMenu.ItemIndicator>
        <CheckIcon class="size-3.5 text-accent" />
      </ContextMenu.ItemIndicator>
    </ContextMenu.RadioItem>
  );
}

/** The checkbox and the title: the header cells that never move or hide. */
const FIXED_COLUMNS: ReadonlySet<string> = new Set(['indicator', 'content']);
const HEADER_CELL = '[role="columnheader"][data-column]';
const HEADER_CONTROL = 'button, [tabindex]';

const isMenuKey = (event: KeyboardEvent) =>
  event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10');

/**
 * The right-click menu of a task list's column headers. The header cell
 * under the pointer, or holding the focus, is the menu's column: it reads
 * the cell's `data-column`.
 */
export function TaskColumnHeaderMenu(
  props: ParentProps<{
    columns: TaskColumns;
    /** The columns the header draws after the title, left to right. */
    shown: readonly TaskListColumn[];
    /** The sort of a header cell, by its `data-column`. */
    sortOf: (column: string) => TaskColumnSort | undefined;
    disabled?: boolean;
  }>
) {
  const [target, setTarget] = createSignal<string>();
  // The control a key press opened the menu from, and its list. It gets
  // the focus back.
  let opener: { control: HTMLElement; list: Element | null } | undefined;

  const fixed = () => FIXED_COLUMNS.has(target() ?? '');
  const index = () => props.shown.findIndex(({ id }) => id === target());
  const neighbour = (step: -1 | 1) =>
    fixed() || index() < 0 ? undefined : props.shown[index() + step];
  const sort = createMemo(() => {
    const column = target();
    return column === undefined ? undefined : props.sortOf(column);
  });
  // Read only in the open menu: the first read of `available()` loads the
  // custom properties.
  const hidden = () => {
    const shownIds = new Set(props.columns.shown().map(({ spec }) => spec.id));
    return props.columns.available().filter(({ id }) => !shownIds.has(id));
  };

  const move = (step: -1 | 1) => {
    const column = target();
    const beside = neighbour(step);
    if (!column || !beside) return;
    props.columns.move(column, beside.id, step < 0 ? 'before' : 'after');
  };
  // A column added from the title's menu goes first.
  const addColumn = (id: string) => {
    const column = target();
    const first = props.shown[0];
    props.columns.toggle(id);
    if (column && !fixed()) props.columns.move(id, column, 'after');
    else if (first) props.columns.move(id, first.id, 'before');
  };

  // A list's first layout draws a new header: the focus goes to it.
  onCleanup(() => {
    if (opener) queueMicrotask(returnFocus);
  });

  // Back to the control the menu opened from, or the same place in its
  // column's header when the header was drawn again. A hidden column's
  // place goes to the title.
  const returnFocus = () => {
    const from = opener;
    opener = undefined;
    if (!from) return;
    if (from.control.isConnected) {
      from.control.focus({ preventScroll: true });
      return;
    }
    const cells = [...(from.list?.querySelectorAll(HEADER_CELL) ?? [])];
    const cell =
      cells.find((each) => each.getAttribute('data-column') === target()) ??
      cells.find((each) => each.getAttribute('data-column') === 'content');
    cell?.querySelector<HTMLElement>(HEADER_CONTROL)?.focus();
  };

  // The header cell the open menu belongs to carries `data-menu-open`, which
  // keeps its menu button shown.
  let menuCell: Element | undefined;
  const markOpenCell = (open: boolean) => {
    if (open) menuCell?.setAttribute('data-menu-open', '');
    else {
      menuCell?.removeAttribute('data-menu-open');
      menuCell = undefined;
    }
  };

  return (
    <ContextMenu onOpenChange={markOpenCell}>
      <ContextMenu.Trigger as="div" class="contents" disabled={props.disabled}>
        <div
          class="contents"
          onContextMenu={(event) => {
            const cell =
              event.target instanceof Element
                ? event.target.closest(HEADER_CELL)
                : null;
            const column = cell?.getAttribute('data-column');
            // Between two cells the browser's own menu opens.
            if (cell && column) {
              setTarget(column);
              menuCell = cell;
            } else event.stopPropagation();
          }}
          onKeyDown={(event) => {
            const control = event.target;
            if (props.disabled || !isMenuKey(event)) return;
            if (!(control instanceof HTMLElement)) return;
            const cell = control.closest(HEADER_CELL);
            if (!cell) return;
            event.preventDefault();
            event.stopPropagation();
            opener = { control, list: control.closest('[role="grid"]') };
            const box = cell.getBoundingClientRect();
            cell.dispatchEvent(
              new MouseEvent('contextmenu', {
                bubbles: true,
                cancelable: true,
                clientX: box.left,
                clientY: box.bottom,
              })
            );
          }}
        >
          {props.children}
        </div>
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenuContent
          class="min-w-48 max-w-[min(22rem,calc(100vw-1rem))]"
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            returnFocus();
          }}
        >
          <Show when={sort()}>
            {(columnSort) => (
              <>
                {/* Kobalte radio items only work inside a RadioGroup. The
                    chosen direction ends in a check, as in the view's
                    dropdowns. */}
                {/* The menu's list is items-start: a group is as wide as its
                    items unless it says w-full. */}
                <ContextMenu.RadioGroup
                  class="w-full"
                  value={columnSort().direction() ?? ''}
                  onChange={(direction) => {
                    if (direction === 'asc' || direction === 'desc')
                      columnSort().setDirection(direction);
                  }}
                >
                  <SortDirectionItem
                    value="asc"
                    text={t('viewMenus.sortAscending')}
                  />
                  <SortDirectionItem
                    value="desc"
                    text={t('viewMenus.sortDescending')}
                  />
                </ContextMenu.RadioGroup>
                <MenuSeparator />
              </>
            )}
          </Show>
          <Show when={!fixed()}>
            <MenuItem
              icon={HideIcon}
              text={t('viewMenus.hideColumn')}
              onClick={() => {
                const column = target();
                if (column) props.columns.toggle(column);
              }}
            />
          </Show>
          <MenuItem
            icon={ArrowLeftIcon}
            text={t('viewMenus.moveLeft')}
            disabled={!neighbour(-1)}
            onClick={() => move(-1)}
          />
          <MenuItem
            icon={ArrowRightIcon}
            text={t('viewMenus.moveRight')}
            disabled={!neighbour(1)}
            onClick={() => move(1)}
          />
          <MenuSeparator />
          <ContextMenu.Sub>
            <SubTrigger
              icon={AddColumnIcon}
              text={t('viewMenus.addColumn')}
              disabled={hidden().length === 0}
            />
            <ContextMenuContent
              submenu
              class="min-w-48 max-w-[min(22rem,calc(100vw-1rem))]"
            >
              <For each={hidden()}>
                {(column) => (
                  <MenuItem
                    icon={taskColumnIcon(column)}
                    iconClass="text-ink-muted"
                    text={column.label}
                    onClick={() => addColumn(column.id)}
                  />
                )}
              </For>
            </ContextMenuContent>
          </ContextMenu.Sub>
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  );
}
