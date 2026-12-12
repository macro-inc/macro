import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { mergeRefs } from '@solid-primitives/refs';
import { cn } from '@ui/utils/classname';
import {
  createContext,
  createSignal,
  type JSX,
  Show,
  splitProps,
  useContext,
  type ValidComponent,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { CustomScrollbar } from './CustomScrollbar';

const ScrollAreaContext = createContext<{
  viewport: () => HTMLDivElement | undefined;
  setViewport: (element: HTMLDivElement) => void;
}>();

function useScrollArea() {
  const context = useContext(ScrollAreaContext);
  if (!context) throw new Error('ScrollArea parts require ScrollArea.Root');
  return context;
}

function Root(props: JSX.HTMLAttributes<HTMLDivElement>) {
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const [local, rest] = splitProps(props, ['class', 'children']);
  return (
    <ScrollAreaContext.Provider value={{ viewport, setViewport }}>
      <div
        class={cn('relative flex min-h-0 min-w-0 flex-col', local.class)}
        {...rest}
      >
        {local.children}
      </div>
    </ScrollAreaContext.Provider>
  );
}

/** The original native scroll owner; refs, events, data attributes and sticky children stay here. */
function Viewport(
  props: JSX.HTMLAttributes<HTMLDivElement> & { as?: ValidComponent }
) {
  const context = useScrollArea();
  const [local, rest] = splitProps(props, ['as', 'class', 'ref']);
  return (
    <Dynamic
      component={local.as ?? 'div'}
      ref={mergeRefs(context.setViewport, local.ref)}
      class={cn(
        'min-h-0 min-w-0 flex-1 overflow-y-auto not-touch:scrollbar-hidden',
        local.class
      )}
      {...rest}
    />
  );
}

function Scrollbar(props: {
  class?: string;
  horizontal?: boolean;
  insets?: { start: number; end: number };
  onScrollIntent?: (delta: number) => void;
  /** False keeps the bar shown whenever the viewport overflows. */
  autoHide?: boolean;
  /** `hover` shows the bar only while hovered, not on scrolling or mounting. */
  reveal?: 'scroll' | 'hover';
  /** Shows the bar as hovering would, for a surface beyond the viewport. */
  revealed?: boolean;
  /** Milliseconds the bar stays shown once its reveal ends. */
  hideDelay?: number;
}) {
  const context = useScrollArea();
  return (
    <CustomScrollbar
      {...props}
      enabled={!isTouchDevice()}
      scrollContainer={context.viewport}
      watchContent
    />
  );
}

/** Native scrolling with the app's existing overlay scrollbar, without changing content geometry. */
export const ScrollArea = { Root, Viewport, Scrollbar };

/**
 * Scrolls the viewport, and only the viewport, so a focused row is in view.
 * Kobalte menus and listboxes focus rows without scrolling and then scroll
 * their own content element, which no longer scrolls once the list sits in a
 * `MenuScrollArea`.
 */
function keepFocusedRowInView(event: FocusEvent) {
  const viewport = event.currentTarget;
  const row = event.target;
  if (!(viewport instanceof HTMLElement) || !(row instanceof HTMLElement)) {
    return;
  }
  // Solid delegates focusin across portals, so a submenu's rows arrive here
  // too; they live outside this viewport.
  if (!viewport.contains(row)) return;
  const viewportRect = viewport.getBoundingClientRect();
  const rowRect = row.getBoundingClientRect();
  // Focus on something as tall as the viewport (a whole listbox) is not a row.
  if (rowRect.height >= viewportRect.height) return;
  if (rowRect.top < viewportRect.top) {
    viewport.scrollTop -= viewportRect.top - rowRect.top;
  } else if (rowRect.bottom > viewportRect.bottom) {
    viewport.scrollTop += rowRect.bottom - viewportRect.bottom;
  }
}

/**
 * A menu's scrolling list. Its bar stays shown while the list overflows, so a
 * menu cut short by the room it opens in shows there is more; a list that fits
 * shows no bar. Props go to the viewport, which owns the scroll.
 */
export function MenuScrollArea(props: JSX.HTMLAttributes<HTMLDivElement>) {
  const [local, rest] = splitProps(props, ['class', 'onFocusIn']);
  // flex-auto, not flex-1: a menu sizes its list with height or max-height,
  // which a zero flex basis would ignore. In a column the list fills the room
  // the menu gives it and shrinks to fit when that room is short.
  return (
    <Root class="flex-auto self-stretch">
      <Viewport
        class={cn('flex-auto overflow-x-hidden', local.class)}
        onFocusIn={(event) => {
          keepFocusedRowInView(event);
          const handler = local.onFocusIn;
          if (typeof handler === 'function') handler(event);
          else if (handler) handler[0](handler[1], event);
        }}
        {...rest}
      />
      {/* Menus render in many jsdom unit tests, which lack ResizeObserver. */}
      <Show when={typeof ResizeObserver !== 'undefined'}>
        <Scrollbar autoHide={false} />
      </Show>
    </Root>
  );
}
