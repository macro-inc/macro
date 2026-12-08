/**
 * The editor's right-side panes on a phone: a bottom sheet over the lower
 * part of the screen, so the slide stays in view above it, with the pane's
 * title, actions, tabs and body. Dragged down, it closes the pane.
 */

import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { Show } from 'solid-js';
import type { PaneFrameProps } from '../../components/pane-controls';

export function SheetPaneFrame(props: PaneFrameProps) {
  return (
    <MobileDrawer
      open
      // No focus back to the toolbar button: the pane's close hands focus
      // to the slide, so its next tap edits.
      onOpenChange={(open) => !open && props.onClose()}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Content
          opaque
          aria-label={props.title}
          data-testid={props.testId}
          maxHeight={60}
          targetHeight={50}
          // A pane's popovers (a color picker, a select) portal outside the
          // sheet; a tap in one stays with it instead of closing the pane.
          onOutsidePointer={(event: PointerEvent) => {
            if (
              event.target instanceof Element &&
              event.target.closest('[data-popper-positioner]')
            )
              event.preventDefault();
          }}
        >
          <MobileDrawer.Handle class="pb-1" />
          <div class="flex shrink-0 items-center gap-2 px-4 pb-2">
            <MobileDrawer.Title class="min-w-0 flex-1 truncate font-semibold text-base text-ink">
              {props.title}
            </MobileDrawer.Title>
            {props.actions}
          </div>
          <Show when={props.tabs}>
            <div class="shrink-0 px-3 pb-2">{props.tabs}</div>
          </Show>
          <MobileDrawer.ScrollBody>{props.children}</MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
