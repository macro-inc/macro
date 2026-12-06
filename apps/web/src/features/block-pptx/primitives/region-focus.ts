/**
 * F6 and Shift+F6 move the keyboard between the editor's regions, as in
 * PowerPoint: the ribbon, the slide rail, the stage, the speaker notes, and
 * the status bar. A region is an element marked `data-pptx-region`; F6
 * focuses the element inside it marked `data-pptx-region-focus` (the
 * ribbon's current tab), or else its first focusable element, or the region
 * itself.
 */

const FOCUSABLE =
  'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** The regions under `root`, in document order, that are on screen. */
function regionsIn(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>('[data-pptx-region]')].filter(
    (r) => r.getClientRects().length > 0
  );
}

/** Where focus lands in a region. */
function entryOf(region: HTMLElement): HTMLElement {
  const marked = region.querySelector<HTMLElement>('[data-pptx-region-focus]');
  if (marked) return marked;
  if (region.matches(FOCUSABLE)) return region;
  return region.querySelector<HTMLElement>(FOCUSABLE) ?? region;
}

/**
 * Moves focus to the next region (or the previous one, `back`) from the one
 * holding focus; from outside every region, to the first (or last).
 */
export function cycleRegion(root: HTMLElement, back: boolean) {
  const regions = regionsIn(root);
  if (regions.length === 0) return;
  const active = document.activeElement;
  const at = regions.findIndex(
    (r) => active instanceof Node && r.contains(active)
  );
  const next =
    at < 0
      ? back
        ? regions.length - 1
        : 0
      : (at + (back ? -1 : 1) + regions.length) % regions.length;
  const target = entryOf(regions[next]);
  if (!target.matches(FOCUSABLE) && !target.hasAttribute('tabindex'))
    target.tabIndex = -1;
  target.focus({ preventScroll: true });
}
