/**
 * How tall an artifact embedded in a document is. It fits the page's content,
 * as reported by the page, within bounds; until the page reports it, it
 * takes a default height. Resizing the card by hand replaces fitting.
 */

/** The page's height before it reports its content's. */
export const EMBED_DEFAULT_HEIGHT = 320;
export const EMBED_MIN_HEIGHT = 48;
/** Taller content scrolls inside the embed. */
export const EMBED_MAX_HEIGHT = 1600;
/**
 * An artifact in an agent conversation stays shorter than a screen, so the
 * conversation around it can still be read and scrolled past it.
 */
export const CHAT_MAX_HEIGHT = 640;

/**
 * The embed's height for the page's reported content height, up to `max`
 * (taller content scrolls inside the page).
 */
export function fitEmbedHeight(
  contentHeight: number | undefined,
  max: number = EMBED_MAX_HEIGHT
): number {
  if (contentHeight === undefined || !Number.isFinite(contentHeight)) {
    return Math.min(max, EMBED_DEFAULT_HEIGHT);
  }
  const height = Math.ceil(contentHeight);
  return Math.min(max, Math.max(EMBED_MIN_HEIGHT, height));
}

/**
 * Whether a card's saved height was set by hand. Resizing saves the card's
 * height in pixels as a number; the default box saves a CSS string, which
 * means the embed fits its page.
 */
export function isResizedByHand(height: string | number): boolean {
  return typeof height === 'number' && Number.isFinite(height);
}
