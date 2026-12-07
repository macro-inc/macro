/** The docked sidebar's width bounds, in px, beside the left sidebar's. */
export const TEAMMATE_SIDEBAR_LAYOUT = {
  width: 360,
  min: 300,
  max: 560,
} as const;

/** The narrowest the conversation gets beside the docked sidebar. */
export const CONVERSATION_MIN_PX = 400;

/** Below this pane width the sidebar covers the conversation instead. */
export const DOCK_MIN_PANE_PX =
  CONVERSATION_MIN_PX + TEAMMATE_SIDEBAR_LAYOUT.width;

/**
 * The width to open the sidebar at: the one the person last dragged to,
 * kept within bounds, else the default. A stored value that isn't a finite
 * number (an older or corrupt preference) reads as no choice.
 */
export function teammateSidebarWidth(chosen: number | undefined): number {
  if (chosen === undefined || !Number.isFinite(chosen))
    return TEAMMATE_SIDEBAR_LAYOUT.width;
  return Math.min(
    TEAMMATE_SIDEBAR_LAYOUT.max,
    Math.max(TEAMMATE_SIDEBAR_LAYOUT.min, chosen)
  );
}
