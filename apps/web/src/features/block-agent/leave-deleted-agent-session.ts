import type { Entry, PaneId } from '@app/lib/split-router';
import type { SplitRouter } from '@app/lib/split-router/router/create-router';
import { claimOf } from '@app/lib/split-router/routes/queries';
import { paneRoute } from '@app/routes/app-route';
import {
  type DeletedEntryPage,
  leaveDeletedEntry,
} from '@components/app/split-layout/leave-deleted-entry';

export async function leaveDeletedAgentSession(
  router: SplitRouter,
  sessionId: string,
  pane: PaneId
) {
  await router.settled();
  const shows = (entry: Entry) =>
    claimOf(router.routes, entry.location.route) === `agent:${sessionId}`;
  const openAgents = (target: PaneId) =>
    router.navigatePane(
      target,
      {
        location: {
          route: paneRoute({ id: 'view-agents', params: {} }),
        },
      },
      { replace: true, allowDuplicate: !router.panes().includes(target) }
    );
  const current = router.entry(pane);
  const pages: DeletedEntryPage[] =
    current && shows(current)
      ? [{ pane, openList: () => openAgents(pane) }]
      : [];
  const open = router.panes();
  for (const retained of router.retainedPanes()) {
    const entry = router.entry(retained);
    if (open.includes(retained) || retained === pane || !entry || !shows(entry))
      continue;
    pages.push({ pane: retained, openList: () => openAgents(retained) });
  }
  return leaveDeletedEntry(router, shows, pages);
}
