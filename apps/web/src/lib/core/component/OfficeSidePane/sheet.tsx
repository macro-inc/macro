/**
 * Side panes on a phone or narrow touch tablet: a bottom sheet over the lower
 * part of the screen so the document stays in view above it, with the pane's
 * title, actions, tabs, and scrolling body. Dragged down, it closes the pane.
 */

import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { Show } from 'solid-js';
import type { PaneFrameProps } from './frame';

export function SheetPaneFrame(props: PaneFrameProps) {
  return (
    <MobileDrawer
      open
      // No focus back to the trigger button: closing hands focus back to the
      // editor surface so the next tap edits.
      onOpenChange={(open) => !open && props.onClose()}
      // Popovers inside a pane (pickers, selects) portal outside the
      // sheet; a tap in one stays with it instead of closing the pane.
      onOutsidePointer={(event: PointerEvent) => {
        if (
          event.target instanceof Element &&
          event.target.closest('[data-popper-positioner]')
        )
          event.preventDefault();
      }}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Content
          ref={(el: HTMLElement) => props.ref?.(el)}
          opaque
          aria-label={props.ariaLabel ?? props.title}
          data-testid={props.testId}
          maxHeight={60}
          targetHeight={50}
        >
          <MobileDrawer.Handle class="pb-1" />
          <div class="flex shrink-0 items-center gap-2 px-4 pb-2">
            {/*
              When callers supply an explicit `ariaLabel`, avoid `MobileDrawer.Title`
              so Corvu does not attach `aria-labelledby` and override `aria-label`.
            */}
            <Show
              when={props.ariaLabel}
              fallback={
                <MobileDrawer.Title class="min-w-0 flex-1 truncate font-semibold text-base text-ink">
                  {props.title}
                </MobileDrawer.Title>
              }
            >
              <h2 class="min-w-0 flex-1 truncate font-semibold text-base text-ink">
                {props.title}
              </h2>
            </Show>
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
