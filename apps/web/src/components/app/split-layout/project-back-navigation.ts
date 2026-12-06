import { isProjectSection } from '@app/features/projects/core/project';
import { parseProjectRoute } from '@app/features/projects/core/route';
import {
  type Entry,
  isRecord,
  type PaneId,
  type SplitCloseOptions,
} from '@app/lib/split-router';
import { paneRoute } from '@app/routes/app-route';
import type { SplitContent, SplitHandle } from './layoutManager';

type PaneHistories = Record<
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

function projectDetails(match: unknown) {
  if (!isRecord(match) || match.id !== 'tasks-project') return;
  if (!isRecord(match.params)) return;
  const { projectId, section } = match.params;
  if (typeof projectId !== 'string' || !projectId) return;
  if (!isProjectSection(section)) return;
  return { kind: 'detail' as const, projectId, section };
}

/** Project routes share the Tasks split identity; inspect the route, not its id. */
export function projectLocation(content: SplitContent | null) {
  if (content?.type === 'component') {
    const encoded = parseProjectRoute(content.id);
    if (encoded) {
      return {
        kind: 'detail' as const,
        projectId: encoded.id,
        section: encoded.section,
      };
    }
  }

  return routedProjectLocation(content?.entryMetadata);
}

function routedProjectLocation(location: unknown) {
  if (!isRecord(location) || !isRecord(location.route)) return;
  const matches = location.route.matches;
  if (!Array.isArray(matches)) return;
  const leaf: unknown = matches.at(-1);
  if (!isRecord(leaf)) return;

  switch (leaf.id) {
    case 'tasks-projects':
      return { kind: 'list' as const };
    case 'tasks-project':
      return projectDetails(leaf);
    case 'tasks-project-task': {
      if (!isRecord(leaf.params)) return;
      if (typeof leaf.params.taskId !== 'string' || !leaf.params.taskId) return;
      const parent = projectDetails(matches.at(-2));
      if (parent) return { ...parent, kind: 'task' as const };
      return;
    }
  }
}

/** Nested tasks return to their project; direct project links return to the list. */
export function projectBackFallback(
  content: SplitContent
): SplitContent | undefined {
  const location = projectLocation(content);
  if (!location || location.kind === 'list') return;
  const parent = { id: 'view-tasks', params: {} };
  const route =
    location.kind === 'task'
      ? paneRoute(parent, {
          id: 'tasks-project',
          params: { projectId: location.projectId, section: location.section },
        })
      : paneRoute(parent, {
          id: 'tasks-projects',
          params: { projectsTab: 'projects' },
        });
  return {
    type: 'component',
    id: 'tasks',
    entryMetadata: {
      route,
      ...(isRecord(content.entryMetadata) && {
        search: content.entryMetadata.search,
      }),
    },
  };
}

/** Former section entries are the same phone page, not a Back destination. */
export function runProjectBack(
  handle: Pick<SplitHandle, 'content' | 'goBackTo' | 'replace'>
) {
  const current = projectLocation(handle.content());
  if (!current || current.kind === 'list') return;
  const navigated = handle.goBackTo((content) => {
    const previous = projectLocation(content);
    // Closing a nested task returns to its project, not another task or pane.
    if (current.kind === 'task')
      return (
        previous?.kind === 'detail' && previous.projectId === current.projectId
      );
    // Closing a project skips both former sections and tasks already closed there.
    return (
      !previous ||
      previous.kind === 'list' ||
      previous.projectId !== current.projectId
    );
  });
  if (navigated) return;
  const next = projectBackFallback(handle.content());
  if (next) handle.replace({ next, mergeHistory: true });
}

/** Whether an entry shows a project: its route, or a legacy project entry. */
function showsProject(entry: Entry, projectId: string) {
  const leaf = entry.location.route.matches.at(-1);
  if (leaf?.id === 'legacy-content') {
    const { type, id } = leaf.params;
    if (type === 'initiative') return id === projectId;
    return (
      type === 'component' &&
      typeof id === 'string' &&
      parseProjectRoute(id)?.id === projectId
    );
  }
  const location = routedProjectLocation(entry.location);
  return location?.kind !== 'list' && location?.projectId === projectId;
}

/**
 * After a project is deleted, leaves the page that still shows it the way its
 * Back does. When nothing came before it, its split closes if others are open
 * beside it, so the list beside it never shows twice, and otherwise shows the
 * Projects list; either replaces the browser entry that showed the project.
 * Then drops the project from every pane's history so neither Back nor
 * Forward reopens it.
 */
export async function leaveDeletedProject(
  router: PaneHistories,
  projectId: string,
  page?: { pane: PaneId; openProjects(): unknown }
) {
  const shows = (entry: Entry) => showsProject(entry, projectId);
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
      else await page.openProjects();
    }
  }
  // Removing a pane's entries cancels the navigation it has in flight.
  await router.settled();
  for (const pane of router.panes()) await router.removeEntries(pane, shows);
}
