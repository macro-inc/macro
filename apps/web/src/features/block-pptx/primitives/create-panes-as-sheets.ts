import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMediaQuery } from '@solid-primitives/media';
import type { Accessor } from 'solid-js';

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
