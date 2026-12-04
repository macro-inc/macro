import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type Entry,
  type SplitRoutes,
} from '@app/lib/split-router';
import { createTestPolicy } from '@app/lib/split-router/tests/fixtures';
import { paneRoute } from '@app/routes/app-route';
import {
  appRoute,
  homeSplitRoute,
  notFoundRoute,
  projectDetailRoute,
  projectTaskRoute,
  tasksProjectsRoute,
  tasksSplitRoute,
} from '@app/routes/routes';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import type { SplitContent } from '../layoutManager';
import {
  leaveDeletedProject,
  projectBackFallback,
  projectLocation,
} from '../project-back-navigation';

const projectId = '01992d2f-8444-7000-8000-000000000001';

function projectContent(section: string): SplitContent {
  return {
    type: 'component',
    id: 'tasks',
    entryMetadata: {
      route: paneRoute(
        { id: 'view-tasks', params: {} },
        { id: 'tasks-project', params: { projectId, section } }
      ),
    },
  };
}

describe('projectLocation', () => {
  it.each(['overview', 'tasks', 'time'])(
    'reads a project on its %s section, so its pane keeps Back',
    (section) => {
      expect(projectLocation(projectContent(section))).toEqual({
        kind: 'detail',
        projectId,
        section,
      });
      expect(projectBackFallback(projectContent(section))).toBeDefined();
    }
  );

  it('reads no project from an unknown section', () => {
    expect(projectLocation(projectContent('board'))).toBeUndefined();
  });
});

const routes: SplitRoutes = {
  definitions: [
    {
      ...appRoute,
      children: [
        homeSplitRoute,
        {
          ...tasksSplitRoute,
          children: [
            tasksProjectsRoute,
            { ...projectDetailRoute, children: [projectTaskRoute] },
          ],
        },
        notFoundRoute,
      ],
    },
  ],
  defaultRoute: () => paneRoute({ id: 'view-home', params: {} }),
};

let disposeRouter: (() => void) | undefined;

afterEach(() => {
  disposeRouter?.();
  disposeRouter = undefined;
});

function openPane(url: string) {
  const router = createRoot((dispose) => {
    disposeRouter = dispose;
    return createSplitRouter({
      routes,
      history: createMemoryHistory(url),
      paneStore: createMemoryPaneStore<Entry>(),
      policy: createTestPolicy().policy,
    });
  });
  const pane = router.panes()[0]!;
  const describeEntry = (entry: Entry) => {
    const leaf = entry.location.route.matches.at(-1)!;
    if (leaf.id !== 'tasks-project') return leaf.id;
    return `${leaf.params.projectId}/${leaf.params.section}`;
  };
  return {
    router,
    pane,
    open: (path: string) => router.navigatePane(pane, path),
    /** The pane's history, and where its cursor is. */
    history: () => {
      const snapshot = router.history(pane)!;
      return {
        entries: snapshot.entries.map(describeEntry),
        current: describeEntry(snapshot.entries[snapshot.index]!),
      };
    },
    leave: (deleted: string) =>
      leaveDeletedProject(router, pane, deleted, () =>
        router.navigatePane(pane, '/tasks/projects', { replace: true })
      ),
  };
}

describe('leaveDeletedProject', () => {
  const deleted = '01992d2f-8444-7000-8000-0000000000d1';
  const other = '01992d2f-8444-7000-8000-0000000000d2';

  it('returns to the list it came from, out of reach of Back and Forward', async () => {
    const pane = openPane('/tasks/projects');
    await pane.open(`/tasks/projects/${deleted}/overview`);
    await pane.open(`/tasks/projects/${deleted}/tasks`);
    await pane.router.navigatePane(pane.pane, -1);

    await pane.leave(deleted);

    expect(pane.history()).toEqual({
      entries: ['tasks-projects'],
      current: 'tasks-projects',
    });
  });

  it('opens the Projects list in place of a project nothing came before', async () => {
    const pane = openPane(`/tasks/projects/${deleted}/overview`);

    await pane.leave(deleted);

    expect(pane.history()).toEqual({
      entries: ['tasks-projects'],
      current: 'tasks-projects',
    });
  });

  it('returns to the project before it and keeps that one', async () => {
    const pane = openPane(`/tasks/projects/${other}/overview`);
    await pane.open(`/tasks/projects/${deleted}/overview`);

    await pane.leave(deleted);

    expect(pane.history()).toEqual({
      entries: [`${other}/overview`],
      current: `${other}/overview`,
    });
  });
});
