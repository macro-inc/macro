import type { PaneId } from '@app/lib/split-router';
import type { SplitRouter } from '@app/lib/split-router/router/create-router';
import {
  type DeletedEntryPage,
  leaveDeletedEntry,
  showsDocument,
} from '@components/app/split-layout/leave-deleted-entry';

export function parkedDocumentPages(
  router: SplitRouter,
  documentId: string,
  returnToList: (pane: PaneId) => unknown
): DeletedEntryPage[] {
  const shows = showsDocument(router.routes, documentId);
  const open = router.panes();
  const pages: DeletedEntryPage[] = [];
  for (const pane of router.retainedPanes()) {
    const entry = router.entry(pane);
    if (open.includes(pane) || !entry || !shows(entry)) continue;
    pages.push({
      pane,
      openList: () => {
        if (
          entry.location.route.matches.some((match) => match.id === 'drive')
        ) {
          return router.navigatePane(
            pane,
            {
              location: {
                ...entry.location,
                route: {
                  matches: [
                    entry.location.route.matches[0],
                    ...entry.location.route.matches.slice(1, -1),
                  ],
                },
              },
            },
            { replace: true }
          );
        }
        return returnToList(pane);
      },
    });
  }
  return pages;
}

export async function leaveDeletedMarkdownBlock(
  router: SplitRouter,
  documentId: string,
  returnToList: (options: { replace: true }, pane?: PaneId) => unknown
) {
  const shows = showsDocument(router.routes, documentId);
  await router.settled();
  const pages = parkedDocumentPages(router, documentId, (pane) =>
    returnToList({ replace: true }, pane)
  );
  await returnToList({ replace: true });
  await leaveDeletedEntry(router, shows, pages);
}
