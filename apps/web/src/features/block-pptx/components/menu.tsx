/**
 * The editor's right-click menus and submenus. Each is as wide as its longest
 * row (label plus shortcut), at least 14rem and never wider than the screen,
 * so no label is cut off and the shortcuts line up on the right.
 */

import { ContextMenuContent, SubTrigger } from '@core/component/ContextMenu';
import { ContextMenu } from '@kobalte/core/context-menu';
import { cn } from '@ui';
import type { JSX } from 'solid-js';

/** A right-click menu's content. */
export function MenuContent(props: {
  /** Extra classes, such as a scroll height. */
  class?: string;
  /** Runs after the menu's own focus restore when it closes. */
  onCloseAutoFocus?: (event: Event) => void;
  children: JSX.Element;
}) {
  return (
    <ContextMenuContent
      class={cn('w-max min-w-56 max-w-[calc(100vw-1rem)]', props.class)}
      onCloseAutoFocus={props.onCloseAutoFocus}
    >
      {props.children}
    </ContextMenuContent>
  );
}

/**
 * An empty icon slot. Rows without an icon of their own keep their labels in
 * line with their neighbours', as PowerPoint's menus do (an unticked toggle,
 * a layout that is not the current one).
 */
export function NoIcon(props: { class?: string }) {
  return <span aria-hidden="true" class={props.class} />;
}

/** A submenu row and the menu it opens. */
export function MenuSub(props: {
  text: string;
  icon?: JSX.Element;
  disabled?: boolean;
  /** Extra classes for the submenu's content, such as a scroll height. */
  class?: string;
  children: JSX.Element;
}) {
  return (
    <ContextMenu.Sub overlap gutter={2}>
      <SubTrigger
        text={props.text}
        icon={props.icon}
        disabled={props.disabled}
      />
      <ContextMenuContent
        submenu
        class={cn('w-max min-w-56 max-w-[calc(100vw-1rem)]', props.class)}
      >
        {props.children}
      </ContextMenuContent>
    </ContextMenu.Sub>
  );
}
