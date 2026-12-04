import type { VirtualItem } from '@tanstack/solid-virtual';

/** The visible band of the list, in row coordinates. */
export type AnchorViewport = { top: number; bottom: number };

/**
 * The row a scroll snapshot anchors on: the first anchorable row in view, or
 * when none is in view (only activity rows or a call panel there), the
 * anchorable row nearest to it, above or below. A snapshot without an anchor
 * falls back to an absolute offset, which means another message in any other
 * loaded window.
 */
export function pickScrollAnchor(
  visible: readonly VirtualItem[],
  all: () => readonly VirtualItem[],
  viewport: AnchorViewport,
  anchorable: (key: string) => boolean
): VirtualItem | undefined {
  const inView = visible.find((item) => anchorable(String(item.key)));
  if (inView) return inView;

  let nearest: VirtualItem | undefined;
  let nearestDistance = Number.POSITIVE_INFINITY;
  for (const item of all()) {
    if (!anchorable(String(item.key))) continue;
    const distance =
      item.end <= viewport.top
        ? viewport.top - item.end
        : Math.max(0, item.start - viewport.bottom);
    if (distance < nearestDistance) {
      nearest = item;
      nearestDistance = distance;
    }
  }
  return nearest;
}
