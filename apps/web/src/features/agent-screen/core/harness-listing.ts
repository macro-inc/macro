/**
 * What the harness list says about the computer a screen opens:
 * - `listed`: it has it;
 * - `absent`: a list fetched since the view opened doesn't have it. That
 *   alone isn't deletion: the list holds only computers the viewer may run,
 *   so the ticket decides, unless the view saw it listed before;
 * - `unknown`: still loading, or only a list from before the view opened,
 *   which may predate a new computer, lacks it (it is fetched again);
 * - `unavailable`: that fetch failed, so the ticket decides.
 */
export type HarnessListing = 'listed' | 'absent' | 'unknown' | 'unavailable';

export function harnessListing(
  query: {
    isPending: boolean;
    data: readonly { id: string }[] | undefined;
    dataUpdatedAt: number;
    errorUpdatedAt: number;
  },
  harnessId: string,
  openedAt: number
): HarnessListing {
  // Reading `data` while pending would suspend the screen.
  if (query.isPending) return 'unknown';
  if (query.data?.some((each) => each.id === harnessId)) return 'listed';
  if (query.dataUpdatedAt >= openedAt) return 'absent';
  if (query.errorUpdatedAt >= openedAt) return 'unavailable';
  return 'unknown';
}
