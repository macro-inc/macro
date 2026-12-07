import { PopupPositioner } from '@core/component/GeneralizedPopup/PopupPositioner';
import { Toolbar, type ToolbarProps } from '@ui/components/Toolbar';
import { cn } from '@ui/utils/classname';
import { type JSX, type Ref, splitProps } from 'solid-js';

/** Gap between the anchor's first line and the toolbar. */
export const FLOATING_TOOLBAR_OFFSET = 8;
/** Free space above the anchor below which the toolbar moves under it. */
export const FLOATING_TOOLBAR_MIN_SPACE_ABOVE = 48;
/** Margin kept between the toolbar and the edges of its column. */
export const FLOATING_TOOLBAR_EDGE_PADDING = 8;

export type FloatingToolbarProps = {
  /** Element the toolbar sits above, left aligned to its start. */
  anchor: HTMLElement;
  /** The editor's text column; the toolbar never leaves it. */
  column?: Element;
  children: JSX.Element;
  /** Forwarded to the positioned container, e.g. for focus-out checks. */
  ref?: Ref<HTMLDivElement>;
};

/**
 * The document's floating toolbar: 8px above its anchor and left aligned to
 * it, below the anchor only when less than 48px is free above, and clamped
 * inside the editor column, and hidden while the anchor is scrolled out of
 * view. Shared by the text selection toolbar, the image
 * toolbar and the insert bar, so they look and move the same way.
 */
export function FloatingToolbar(props: FloatingToolbarProps) {
  return (
    <PopupPositioner
      anchor={props.anchor}
      placement="top-start"
      offset={FLOATING_TOOLBAR_OFFSET}
      minSpaceAbove={FLOATING_TOOLBAR_MIN_SPACE_ABOVE}
      shiftPadding={FLOATING_TOOLBAR_EDGE_PADDING}
      shiftBoundary={props.column}
      useBlockBoundary
      hideWhenAnchorHidden
      ref={props.ref}
    >
      {props.children}
    </PopupPositioner>
  );
}

/**
 * The floating toolbar's surface: 28px buttons with 2px gaps and 1px
 * separators. Compose it with `Toolbar.Button`, `Toolbar.Group` and
 * `Toolbar.Divider`.
 */
export function FloatingToolbarSurface(props: ToolbarProps) {
  const [local, rest] = splitProps(props, ['class', 'size']);
  return (
    <Toolbar
      size={local.size ?? 'sm'}
      class={cn('gap-0.5', local.class)}
      {...rest}
    />
  );
}
