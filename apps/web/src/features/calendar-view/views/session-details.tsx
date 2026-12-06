import { handleOpenEventOutsidePress } from '@app/features/calendar/utils/open-event-outside-press';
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
  onClose: () => void;
  children: JSX.Element;
}) {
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
            class="menu-surface portal-scope z-modal w-80 max-w-[calc(100vw-32px)] p-3 outline-none"
            onInteractOutside={handleOpenEventOutsidePress}
            onOpenAutoFocus={(event) => {
              // As event details: keep the keyboard on the calendar's keys.
              event.preventDefault();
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
