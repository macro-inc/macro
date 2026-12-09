import { isProjectSection } from '@app/features/projects/core/project';
import { parseProjectRoute } from '@app/features/projects/core/route';
import { type Entry, isRecord, type PaneId } from '@app/lib/split-router';
import type { SplitRouter } from '@app/lib/split-router/router/create-router';
import { paneRoute } from '@app/routes/app-route';
import type { SplitContent, SplitHandle } from './layoutManager';
import {
  type DeletedEntryPage,
  leaveDeletedEntry,
  type PaneHistories,
} from './leave-deleted-entry';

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
 * Back does (`leaveDeletedEntry`), to the Projects list when nothing came
 * before it and its split is alone.
 */
export async function leaveDeletedProject(
  router: PaneHistories & Pick<SplitRouter, 'navigatePane'>,
  projectId: string,
  page?: { pane: PaneId; openProjects(): unknown }
) {
  await router.settled();
  const shows = (entry: Entry) => showsProject(entry, projectId);
  const pages: DeletedEntryPage[] = page
    ? [{ pane: page.pane, openList: page.openProjects }]
    : [];
  const open = router.panes();
  for (const pane of router.retainedPanes()) {
    const entry = router.entry(pane);
    if (open.includes(pane) || pane === page?.pane || !entry || !shows(entry))
      continue;
    pages.push({
      pane,
      openList: () =>
        router.navigatePane(pane, '/tasks/projects', {
          replace: true,
          allowDuplicate: true,
        }),
    });
  }
  return leaveDeletedEntry(router, shows, pages);
}
