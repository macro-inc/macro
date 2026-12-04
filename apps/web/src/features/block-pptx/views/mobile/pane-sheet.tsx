/**
 * The editor's right-side panes on a phone: a bottom sheet over the lower
 * part of the screen, so the slide stays in view above it, with the pane's
 * title, actions, tabs and body. Dragged down, it closes the pane.
 */

import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMediaQuery } from '@solid-primitives/media';
import { type Accessor, Show } from 'solid-js';
import type { PaneFrameProps } from '../../components/pane-controls';

/**
 * Whether the right-side panes open as bottom sheets: on phones, and on
 * touch tablets held upright, where a 320px pane beside the slide rail would
 * leave the slide a third of the width.
 */
export function createPanesAsSheets(): Accessor<boolean> {
  // Turning a tablet over changes the answer with the pane open.
  const narrow = createMediaQuery('(max-width: 899px)');
  return () => isMobile() || (isTouchDevice() && narrow());
}

export function SheetPaneFrame(props: PaneFrameProps) {
  return (
    <MobileDrawer
      open
      onOpenChange={(open) => !open && props.onClose()}
      restoreFocus
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Content
          opaque
          aria-label={props.title}
          data-testid={props.testId}
          maxHeight={60}
          targetHeight={50}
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
