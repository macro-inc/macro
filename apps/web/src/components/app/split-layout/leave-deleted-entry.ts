import {
  claimOf,
  type Entry,
  type PaneId,
  type SplitCloseOptions,
  type SplitRoutesManifest,
} from '@app/lib/split-router';

export type PaneHistories = Record<
  'goBackTo' | 'removeEntries',
  (
    pane: PaneId,
    predicate: (entry: Entry) => boolean
  ) => boolean | Promise<boolean>
> & {
  panes(): readonly PaneId[];
  entry(pane: PaneId): Entry | undefined;
  settled(): Promise<void>;
  close(pane: PaneId, options: SplitCloseOptions): boolean | Promise<boolean>;
};

/**
 * After an item is deleted, leaves the page that still shows it the way its
 * Back does. When nothing came before it, its split closes if others are open
 * beside it, so the list beside it never shows twice, and otherwise shows the
 * item's list; either replaces the browser entry that showed the item. Then
 * drops the item from every pane's history so neither Back nor Forward
 * reopens it.
 */
export async function leaveDeletedEntry(
  router: PaneHistories,
  shows: (entry: Entry) => boolean,
  page?: { pane: PaneId; openList(): unknown }
) {
  if (page && !(await router.goBackTo(page.pane, (entry) => !shows(entry)))) {
    // Also false when another navigation superseded the way back: let it land.
    await router.settled();
    const current = router.entry(page.pane);
    if (current && shows(current)) {
      const open = router.panes();
      // Closing a parked pane (its tab in the background) would keep that tab from showing again.
      const beside = open.includes(page.pane) && open.length > 1;
      if (beside)
        await router.close(page.pane, { replace: true, forget: shows });
      else await page.openList();
    }
  }
  // Removing a pane's entries cancels the navigation it has in flight.
  await router.settled();
  for (const pane of router.panes()) await router.removeEntries(pane, shows);
}

/** Whether an entry shows a document, a task included, on any route. */
export function showsDocument(routes: SplitRoutesManifest, documentId: string) {
  return (entry: Entry) => {
    const claim = claimOf(routes, entry.location.route);
    if (!claim?.startsWith('block:')) return false;
    return claim.endsWith(`:${documentId}`);
  };
}
