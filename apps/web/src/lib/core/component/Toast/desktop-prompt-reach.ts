import { createSignal } from 'solid-js';

/**
 * Viewport-edge footprint of the desktop persistent prompt and reminder stack
 * once it settles, in px from the bottom-right corner; zero while none shows.
 * `ToastRegion` sets it once per show or hide, never per animation frame, so
 * views that leave room for the prompt restyle only themselves, and only then.
 */
export interface DesktopPromptReach {
  /** Distance in px from the viewport bottom to the prompt stack's top edge. */
  bottom: number;
  /** Distance in px from the viewport right to the prompt stack's left edge. */
  right: number;
}

export const EMPTY_DESKTOP_PROMPT_REACH: DesktopPromptReach = {
  bottom: 0,
  right: 0,
};

export const [desktopPromptReach, setDesktopPromptReach] =
  createSignal<DesktopPromptReach>(EMPTY_DESKTOP_PROMPT_REACH, {
    equals: (prev, next) =>
      prev.bottom === next.bottom && prev.right === next.right,
  });

/**
 * Compute how many pixels from the bottom of `container` must be reserved so
 * content stops `gap` px above the desktop prompt card, or 0 when no prompt
 * overlaps `container`.
 */
export function desktopPromptBottomInset(options: {
  container: { left: number; right: number; bottom: number };
  viewport: { width: number; height: number };
  prompt: DesktopPromptReach;
  gap?: number;
}): number {
  const { container, viewport, prompt, gap = 0 } = options;
  if (prompt.bottom <= 0 || prompt.right <= 0) return 0;

  const promptLeft = viewport.width - prompt.right;
  if (container.right <= promptLeft || container.left >= viewport.width) {
    return 0;
  }

  const promptTop = viewport.height - prompt.bottom;
  return Math.max(0, Math.ceil(container.bottom - (promptTop - gap)));
}
