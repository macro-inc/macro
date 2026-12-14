import { t } from '@app/lib/i18n';
import ArrowDownIcon from '@icon/system/regular/arrow-down.svg';
import DotsIcon from '@icon/system/regular/dots-three.svg';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { cn, RowActionFade, Tooltip } from '@ui';
import { type JSX, Match, Show, Switch } from 'solid-js';
import {
  type ColumnResizeOptions,
  createColumnResize,
} from './columns/create-column-resize';

/** What a header's resize handle does, and the width it reports. */
export type ListColumnResize = ColumnResizeOptions & {
  /** The column's width in the layout, in CSS pixels, for assistive technology. */
  width: number;
  /** A double-click: the column takes its default width. */
  onReset: () => void;
};

/**
 * The strip on a header's right edge that resizes its column: drag it, press
 * Left or Right on it, or double-click it. A thin line on the edge shows
 * where it is, and takes the accent color on hover, on focus and in a drag.
 *
 * It fills the height of its header, so the header is `relative` and as tall
 * as its row. The header also keeps its gap from the column before it as
 * padding, not as a margin: its box then starts and ends where the column
 * does.
 */
export function ListColumnResizeHandle(
  props: ListColumnResize & { label: string }
) {
  const resize = createColumnResize(props);
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={t('viewMenus.resizeColumn', { label: props.label })}
      aria-valuenow={props.width}
      aria-valuemin={props.minWidth}
      aria-valuemax={props.maxWidth}
      tabIndex={0}
      // With the focus here, Left and Right resize: an app hotkey on those
      // keys, such as the list's collapse and expand, must not run first.
      data-owns-keyboard
      class="group/resize absolute inset-y-0 right-0 z-1 w-1.5 cursor-col-resize touch-none select-none outline-none hover:bg-accent/40 focus-visible:bg-accent/40 active:bg-accent/40"
      // Native listeners: what they stop also never reaches a native listener
      // of the header, so a resize is no sort click and no header drag.
      on:pointerdown={resize.onPointerDown}
      on:pointermove={resize.onPointerMove}
      on:pointerup={resize.onPointerUp}
      on:pointercancel={resize.onPointerLost}
      on:lostpointercapture={resize.onPointerLost}
      on:keydown={resize.onKeyDown}
      // A mouse press leaves the keyboard focus where it is, in the list.
      on:mousedown={(event) => {
        event.stopPropagation();
        event.preventDefault();
      }}
      on:click={(event) => event.stopPropagation()}
      on:dblclick={(event) => {
        event.stopPropagation();
        props.onReset();
      }}
    >
      <div
        aria-hidden="true"
        class="pointer-events-none absolute inset-y-2 right-0 w-px bg-edge group-hover/resize:bg-accent group-focus-visible/resize:bg-accent group-active/resize:bg-accent"
      />
    </div>
  );
}

/**
 * The button at a header cell's end that opens the cell's menu. It is
 * always laid over the cell's end, with a fade from the cell's surface, so a
 * cell too narrow for it loses the end of its label under the fade and not
 * its room. It shows on hover and on focus within the cell.
 */
function ListColumnMenuButton(props: { label: string }) {
  return (
    <button
      type="button"
      aria-label={t('viewMenus.columnMenu', { label: props.label })}
      aria-haspopup="menu"
      data-blocks-navigation
      class="absolute inset-y-0 right-2 z-1 isolate flex items-center rounded-r-md pl-5 pr-0.5 text-ink-extra-muted opacity-0 outline-none transition-opacity duration-120 ease-out hover:text-ink focus-visible:opacity-100 group-hover/header:opacity-100 group-focus-within/header:opacity-100 group-data-[menu-open]/header:opacity-100 motion-reduce:transition-none"
      // Native listeners, as on the resize handle: the press is no sort click
      // and no header drag.
      on:mousedown={(event) => {
        event.stopPropagation();
        event.preventDefault();
      }}
      on:click={(event) => {
        event.stopPropagation();
        const cell = event.currentTarget.closest('[role="columnheader"]');
        const box = cell?.getBoundingClientRect();
        if (!cell || !box) return;
        cell.dispatchEvent(
          new MouseEvent('contextmenu', {
            bubbles: true,
            cancelable: true,
            clientX: box.right,
            clientY: box.bottom,
          })
        );
      }}
    >
      <RowActionFade
        surface="var(--color-panel)"
        overlay="transparent"
        class="rounded-r-md"
      />
      <DotsIcon class="size-4" />
    </button>
  );
}

/**
 * A header that a person moves to a new place in its row: by a drag, or with
 * the keyboard while the focus is inside it.
 */
export type ListColumnDrag = {
  /** Takes the header's element: what the pointer drags and drops beside. */
  ref: (element: HTMLElement) => void;
  onMouseDown: (event: MouseEvent) => void;
  onKeyDown: (event: KeyboardEvent) => void;
  /** This header is the one a person is dragging. */
  dragging: boolean;
};

export type ListColumnHeaderProps = {
  label: string;
  area: string;
  /** The column's id, for a list that names its cells in `data-column`. */
  column?: string;
  align?: 'start' | 'end';
  class?: string;
  narrowIcon?: JSX.Element;
  /** Shows `narrowIcon` at every width, with the label in its tooltip. */
  iconOnly?: boolean;
  onWidthChange?: (width: number) => void;
  /** Draws a resize handle on the header's right edge. */
  resize?: ListColumnResize;
  /** Lets a person move the header's column. */
  drag?: ListColumnDrag;
  /**
   * Shows a menu button at the cell's end while the pointer or focus is on
   * the cell. It opens the cell's context menu, so the menu's list must
   * listen for `contextmenu` on the cell.
   */
  menu?: boolean;
  onClick?: () => void;
  active?: boolean;
  reversed?: boolean;
};

/** A shared grid header keeps its label discoverable when columns become icons. */
export function ListColumnHeader(props: ListColumnHeaderProps) {
  const alignment = () =>
    props.align === 'end' ? 'justify-end' : 'justify-start';
  const measureWidth = (element: HTMLElement) => {
    if (props.onWidthChange)
      createResizeObserver(element, ({ width }) =>
        props.onWidthChange?.(width)
      );
  };
  const arrow = () => (
    <ArrowDownIcon
      class={cn(
        'size-3 shrink-0 transition-transform',
        props.reversed && 'rotate-180'
      )}
    />
  );
  const iconOnly = () => props.iconOnly && props.narrowIcon !== undefined;
  const label = () => (
    <>
      <Show when={!iconOnly()}>
        <span
          class={props.narrowIcon ? '@max-[840px]/u-list:hidden' : undefined}
        >
          {props.label}
        </span>
      </Show>
      <Show when={props.narrowIcon}>
        <span
          class={
            iconOnly()
              ? 'inline-flex'
              : 'hidden @max-[840px]/u-list:inline-flex'
          }
        >
          <Tooltip
            label={props.label}
            as="span"
            tabIndex={props.onClick ? undefined : 0}
          >
            {props.narrowIcon}
          </Tooltip>
        </span>
      </Show>
    </>
  );
  return (
    <div
      ref={(element) => props.drag?.ref(element)}
      role="columnheader"
      aria-label={props.label}
      data-column={props.column}
      class={cn(
        'flex min-w-0 items-center',
        alignment(),
        props.narrowIcon &&
          props.align !== 'end' &&
          '@max-[840px]/u-list:justify-center',
        'group/header',
        props.resize || props.menu ? 'relative self-stretch ps-2' : 'ms-2',
        props.drag?.dragging && 'opacity-40',
        props.class
      )}
      style={{ 'grid-area': props.area }}
      onMouseDown={(event) => props.drag?.onMouseDown(event)}
      // A native listener, so a key that moves the column stops here: no
      // ancestor's native listener takes it for a key of its own.
      on:keydown={(event) => props.drag?.onKeyDown(event)}
    >
      <Switch>
        <Match when={props.onClick}>
          {(onClick) => (
            <button
              ref={measureWidth}
              type="button"
              aria-label={props.label}
              data-blocks-navigation
              class={cn(
                'flex h-full w-max shrink-0 items-center gap-1 whitespace-nowrap text-ink-extra-muted hover:text-ink',
                props.active && 'text-ink'
              )}
              onClick={onClick()}
            >
              {label()}
              {arrow()}
            </button>
          )}
        </Match>
        <Match when={props.active}>
          <span
            ref={measureWidth}
            class="flex h-full w-max shrink-0 items-center gap-1 whitespace-nowrap text-ink"
          >
            {label()}
            {arrow()}
          </span>
        </Match>
        <Match when={true}>
          <span class="truncate">{label()}</span>
        </Match>
      </Switch>
      <Show when={props.menu}>
        <ListColumnMenuButton label={props.label} />
      </Show>
      <Show when={props.resize}>
        {(resize) => (
          <ListColumnResizeHandle label={props.label} {...resize()} />
        )}
      </Show>
    </div>
  );
}
