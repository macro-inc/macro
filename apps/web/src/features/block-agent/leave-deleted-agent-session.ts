import type { Entry, PaneId } from '@app/lib/split-router';
import type { SplitRouter } from '@app/lib/split-router/router/create-router';
import { claimOf } from '@app/lib/split-router/routes/queries';
import { paneRoute } from '@app/routes/app-route';
import { leaveDeletedEntry } from '@components/app/split-layout/leave-deleted-entry';

export async function leaveDeletedAgentSession(
  router: SplitRouter,
  sessionId: string,
  pane: PaneId
) {
  await router.settled();
  const shows = (entry: Entry) =>
    claimOf(router.routes, entry.location.route) === `agent:${sessionId}`;
  const current = router.entry(pane);
  return leaveDeletedEntry(
    router,
    shows,
    current && shows(current)
      ? {
          pane,
          openList: () =>
            router.navigatePane(
              pane,
              {
                location: {
                  route: paneRoute({ id: 'view-agents', params: {} }),
                },
              },
              { replace: true }
            ),
        }
      : undefined
  );
}
