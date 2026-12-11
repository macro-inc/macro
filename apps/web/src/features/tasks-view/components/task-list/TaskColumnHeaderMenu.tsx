import { t } from '@app/lib/i18n';
import {
  ContextMenuContent,
  MenuItem,
  MenuSeparator,
  SubTrigger,
} from '@core/component/ContextMenu';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import AddColumnIcon from '@icon/system/regular/columns-plus-right.svg';
import HideIcon from '@icon/system/regular/eye-slash.svg';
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
import type { TaskListColumn } from '../../core/task-columns';
import type { TaskColumns } from '../../primitives/create-task-columns';

export type TaskColumnSortDirection = 'asc' | 'desc';

/** How one header sorts the list, for a column that can sort. */
export type TaskColumnSort = {
  /** The direction the list is sorted by this column in, if it is. */
  direction: Accessor<TaskColumnSortDirection | undefined>;
  setDirection: (direction: TaskColumnSortDirection) => void;
};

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

  return (
    <ContextMenu>
      <ContextMenu.Trigger as="div" class="contents" disabled={props.disabled}>
        <div
          class="contents"
          onContextMenu={(event) => {
            const column =
              event.target instanceof Element
                ? event.target.closest(HEADER_CELL)?.getAttribute('data-column')
                : undefined;
            // Between two cells the browser's own menu opens.
            if (column) setTarget(column);
            else event.stopPropagation();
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
                    radio takes the icon's place, so the labels line up. */}
                <ContextMenu.RadioGroup
                  value={columnSort().direction() ?? ''}
                  onChange={(direction) => {
                    if (direction === 'asc' || direction === 'desc')
                      columnSort().setDirection(direction);
                  }}
                >
                  <MenuItem
                    selectorType="radio"
                    closeOnSelect
                    value="asc"
                    groupValue={columnSort().direction() ?? ''}
                    text={t('viewMenus.sortAscending')}
                  />
                  <MenuItem
                    selectorType="radio"
                    closeOnSelect
                    value="desc"
                    groupValue={columnSort().direction() ?? ''}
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
