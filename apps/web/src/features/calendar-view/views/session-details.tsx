import {
  closeMenuWithoutCreatingEvent,
  handleOpenEventOutsidePress,
} from '@app/features/calendar/utils/open-event-outside-press';
import { Popover } from '@kobalte/core/popover';
import { Layer } from '@ui';
import type { JSX } from 'solid-js';

/**
 * A block's details beside it, placed as event details are: to its right,
 * flipping left, sliding to stay in a short window.
 */
export function SessionDetailsPopover(props: {
  anchor: () => HTMLElement | undefined;
  title: string;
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

  return (
    <Popover
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      getAnchorRect={() => {
        const anchor = props.anchor();
        return anchor?.isConnected ? anchor.getBoundingClientRect() : undefined;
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
            class="menu-surface portal-scope z-modal min-w-80 w-max max-w-[min(26rem,calc(100vw-32px))] p-3.5 outline-none"
            onOpenAutoFocus={(event) => {
              event.preventDefault();
              content?.focus({ preventScroll: true });
            }}
            onInteractOutside={(event) => {
              if (props.outsidePress === 'menu')
                closeMenuWithoutCreatingEvent(event);
              else handleOpenEventOutsidePress(event);
            }}
            onCloseAutoFocus={(event) => {
              const shouldRestoreFocus = !event.defaultPrevented;
              event.preventDefault();
              const anchor = props.anchor();
              if (shouldRestoreFocus && anchor?.isConnected) anchor.focus();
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
