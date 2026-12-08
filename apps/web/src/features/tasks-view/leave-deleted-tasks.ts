import type { Entry } from '@app/lib/split-router';
import type { SplitRouter } from '@app/lib/split-router/router/create-router';
import { paneRoute } from '@app/routes/app-route';
import {
  leaveDeletedEntry,
  showsDocument,
} from '@components/app/split-layout/leave-deleted-entry';

export async function leaveDeletedTasks(
  router: SplitRouter,
  taskIds: readonly string[]
) {
  const predicates = taskIds.map((id) => showsDocument(router.routes, id));
  const shows = (entry: Entry) => predicates.some((matches) => matches(entry));
  for (const pane of router.panes()) {
    const entry = router.entry(pane);
    const leaf = entry?.location.route.matches.at(-1);
    const legacyTask =
      leaf?.id === 'legacy-content' && leaf.params.type === 'task';
    if (
      !entry ||
      !shows(entry) ||
      (leaf?.id !== 'tasks-task' &&
        leaf?.id !== 'tasks-project-task' &&
        leaf?.id !== 'tasks-time-task' &&
        !legacyTask)
    )
      continue;

    await leaveDeletedEntry(router, shows, {
      pane,
      openList: () => {
        if (legacyTask) {
          return router.navigatePane(
            pane,
            { location: { route: paneRoute({ id: 'view-home', params: {} }) } },
            { replace: true }
          );
        }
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
      },
    });
  }
}
