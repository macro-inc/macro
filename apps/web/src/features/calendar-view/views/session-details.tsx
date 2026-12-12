import {
  closeMenuWithoutCreatingEvent,
  handleOpenEventOutsidePress,
} from '@app/features/calendar/utils/open-event-outside-press';
import { Popover } from '@kobalte/core/popover';
import { Layer } from '@ui';
import { type JSX, untrack } from 'solid-js';

/**
 * A block's details beside it, placed as event details are: to its right,
 * flipping left, sliding to stay in a short window.
 */
export function SessionDetailsPopover(props: {
  anchor: () => HTMLElement | undefined;
  title: string;
  returnFocus?: () => HTMLElement | undefined;
  /**
   * `'event'` keeps the popover open on `.fc-event` presses so clicking another
   * block switches selection cleanly; `'menu'` (used from the sidebar) closes
   * immediately on grid clicks so two popovers never stay open at once.
   */
  outsidePress?: 'event' | 'menu';
  onClose: () => void;
  children: JSX.Element;
}) {
  let content: HTMLElement | undefined;
  let returnAnchor = untrack(props.anchor);
  let lastAnchorRect = returnAnchor?.getBoundingClientRect();
  const fallbackFocus = untrack(() => props.returnFocus?.());

  return (
    <Popover
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      getAnchorRect={() => {
        const anchor = props.anchor();
        if (anchor) returnAnchor = anchor;
        if (anchor?.isConnected) {
          const rect = anchor.getBoundingClientRect();
          // FullCalendar can hide an event before detaching it after a date edit.
          if (rect.width > 0 && rect.height > 0) lastAnchorRect = rect;
        }
        return lastAnchorRect;
      }}
      placement="right-start"
      gutter={8}
      flip="left-start"
      slide
      overlap
      fitViewport
    >
      <Popover.Portal>
        <Layer depth={3}>
          <Popover.Content
            ref={content}
            tabIndex={-1}
            class="menu-surface portal-scope z-modal min-w-80 w-92 max-w-[min(26rem,calc(100vw-32px))] p-4 outline-none"
            onOpenAutoFocus={(event) => {
              event.preventDefault();
              // The task link is the card's reading target; Close and completion
              // precede it visually but should not receive initial focus.
              (
                content?.querySelector<HTMLElement>('a[href]') ?? content
              )?.focus({ preventScroll: true });
            }}
            onInteractOutside={(event) => {
              if (props.outsidePress === 'menu')
                closeMenuWithoutCreatingEvent(event);
              else handleOpenEventOutsidePress(event);
            }}
            onCloseAutoFocus={(event) => {
              const shouldRestoreFocus = !event.defaultPrevented;
              event.preventDefault();
              if (shouldRestoreFocus) {
                const target = returnAnchor?.isConnected
                  ? returnAnchor
                  : fallbackFocus;
                if (target?.isConnected) {
                  if (!target.hasAttribute('tabindex')) target.tabIndex = -1;
                  target.focus({ preventScroll: true });
                }
              }
            }}
          >
            <Popover.Title class="sr-only">{props.title}</Popover.Title>
            {props.children}
          </Popover.Content>
        </Layer>
      </Popover.Portal>
    </Popover>
  );
}
