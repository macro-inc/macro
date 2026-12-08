import { claimOf, type PaneId } from '@app/lib/split-router';
import type { SplitRouter } from '@app/lib/split-router/router/create-router';
import { paneRoute } from '@app/routes/app-route';
import { leaveDeletedEntry } from '@components/app/split-layout/leave-deleted-entry';

export function leaveDeletedAgentSession(
  router: SplitRouter,
  sessionId: string,
  pane: PaneId
) {
  return leaveDeletedEntry(
    router,
    (entry) =>
      claimOf(router.routes, entry.location.route) === `agent:${sessionId}`,
    {
      pane,
      openList: () =>
        router.navigatePane(
          pane,
          { location: { route: paneRoute({ id: 'view-agents', params: {} }) } },
          { replace: true }
        ),
    }
  );
}
