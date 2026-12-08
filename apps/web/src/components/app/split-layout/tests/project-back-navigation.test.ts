import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type Entry,
  type PaneId,
  type SplitRoutes,
} from '@app/lib/split-router';
import { createTestPolicy } from '@app/lib/split-router/tests/fixtures';
import { paneRoute } from '@app/routes/app-route';
import {
  appRoute,
  homeSplitRoute,
  legacyContentRoute,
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
        legacyContentRoute,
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
  const browser = createMemoryHistory(url);
  /** Entry ids the tab keeps in session storage, which a reload passes over. */
  const forgotten = new Set<string>();
  const router = createRoot((dispose) => {
    disposeRouter = dispose;
    return createSplitRouter({
      routes,
      history: {
        ...browser,
        forget(entryIds) {
          for (const id of entryIds) forgotten.add(id);
          const remember = browser.forget(entryIds);
          return () => {
            for (const id of entryIds) forgotten.delete(id);
            remember();
          };
        },
      },
      paneStore: createMemoryPaneStore<Entry>(),
      policy: createTestPolicy().policy,
    });
  });
  const pane = router.panes()[0]!;
  const describeEntry = (entry: Entry) => {
    const leaf = entry.location.route.matches.at(-1)!;
    if (leaf.id === 'tasks-project')
      return `${leaf.params.projectId}/${leaf.params.section}`;
    if (leaf.id === 'legacy-content')
      return `${leaf.params.type}:${leaf.params.id}`;
    return leaf.id;
  };
  /** A pane's history, and where its cursor is. */
  const history = (of: PaneId = pane) => {
    const snapshot = router.history(of)!;
    return {
      entries: snapshot.entries.map(describeEntry),
      current: describeEntry(snapshot.entries[snapshot.index]!),
    };
  };
  return {
    router,
    browser,
    pane,
    open: (path: string) => router.navigatePane(pane, path),
    history,
    /** What every pane shows. */
    shown: () => router.panes().map((of) => describeEntry(router.entry(of)!)),
    /** Browser entries showing a project that Back still reaches after a reload. */
    reachableAfterReload: (shown: string) =>
      browser
        .entries()
        .filter((entry) => entry.path.includes(shown))
        .filter(
          (entry) => !entry.state?.panes.some((of) => forgotten.has(of.entry))
        )
        .map((entry) => entry.path),
    /** Deletes a project from the page a pane shows. */
    leave: (deleted: string, from: PaneId = pane) =>
      leaveDeletedProject(router, deleted, {
        pane: from,
        openProjects: () =>
          router.navigatePane(from, '/tasks/projects', { replace: true }),
      }),
    /** A delete that finished after its page was left. */
    forget: (deleted: string) => leaveDeletedProject(router, deleted),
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

  it('closes the split of a project nothing came before, leaving the list beside it', async () => {
    const pane = openPane('/tasks/projects');
    await pane.router.open(`/tasks/projects/${deleted}/overview`, {
      newPane: true,
      source: pane.pane,
    });
    const beside = pane.router.panes()[1]!;

    await pane.leave(deleted, beside);

    expect(pane.shown()).toEqual(['tasks-projects']);
    expect(pane.reachableAfterReload(deleted)).toEqual([]);
    pane.browser.back();
    await pane.router.settled();
    expect(pane.shown()).toEqual(['tasks-projects']);
    pane.browser.forward();
    await pane.router.settled();
    expect(pane.shown()).toEqual(['tasks-projects']);
  });

  it('keeps the other sections of a closed split out of reach after a reload', async () => {
    const pane = openPane('/tasks/projects');
    await pane.router.open(`/tasks/projects/${deleted}/overview`, {
      newPane: true,
      source: pane.pane,
    });
    const beside = pane.router.panes()[1]!;
    await pane.router.navigatePane(beside, `/tasks/projects/${deleted}/tasks`);

    await pane.leave(deleted, beside);

    expect(pane.shown()).toEqual(['tasks-projects']);
    expect(pane.reachableAfterReload(deleted)).toEqual([]);
  });

  it('keeps the project of a closed split out of reach after a reload once the split beside it moved on', async () => {
    const pane = openPane('/tasks/projects');
    await pane.router.open(`/tasks/projects/${deleted}/overview`, {
      newPane: true,
      source: pane.pane,
    });
    const beside = pane.router.panes()[1]!;
    await pane.open('/home');

    await pane.leave(deleted, beside);

    expect(pane.router.panes()).toEqual([pane.pane]);
    expect(pane.reachableAfterReload(deleted)).toEqual([]);
  });

  it('keeps the split of a project whose tab went to the background, so the tab shows again', async () => {
    const pane = openPane('/tasks/projects');
    await pane.router.open(`/tasks/projects/${deleted}/overview`, {
      newPane: true,
      source: pane.pane,
    });
    const beside = pane.router.panes()[1]!;
    await pane.router.openLayout(
      pane.router.layoutFromHref(`/home/~/tasks/projects/${other}/overview`)
    );
    expect(pane.router.panes()).toHaveLength(2);

    await pane.leave(deleted, beside);

    expect(pane.history(beside)).toEqual({
      entries: ['tasks-projects'],
      current: 'tasks-projects',
    });
    const shown = await pane.router.showLayout([pane.pane, beside]);
    expect(shown.status).toBe('committed');
    expect(pane.router.panes()).toEqual([pane.pane, beside]);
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

  it('leaves a project opened through a link on a touch device', async () => {
    const pane = openPane('/tasks/projects');
    await pane.open(`/initiative/${deleted}`);
    expect(pane.history().current).toBe(`initiative:${deleted}`);

    await pane.leave(deleted);

    expect(pane.history()).toEqual({
      entries: ['tasks-projects'],
      current: 'tasks-projects',
    });
  });

  it('skips a project opened as a component, as search and Activity open it', async () => {
    const pane = openPane('/tasks/projects');
    await pane.open(`/component/initiative-view~${deleted}~tasks`);
    expect(pane.history().current).toBe(
      `component:initiative-view~${deleted}~tasks`
    );
    await pane.open(`/tasks/projects/${deleted}/overview`);

    await pane.leave(deleted);

    expect(pane.history()).toEqual({
      entries: ['tasks-projects'],
      current: 'tasks-projects',
    });
  });

  it('keeps a page opened while the way back was still pending', async () => {
    const pane = openPane('/tasks/projects');
    await pane.open(`/tasks/projects/${deleted}/overview`);
    let release!: () => void;
    const held = new Promise<boolean>((resolve) => {
      release = () => resolve(true);
    });
    const unregister = pane.router.registerGuard(pane.pane, 2, () => held);

    const leaving = pane.leave(deleted);
    const opened = pane.open(`/tasks/projects/${other}/overview`);
    unregister();
    release();
    await opened;
    await leaving;

    expect(pane.history()).toEqual({
      entries: ['tasks-projects', `${other}/overview`],
      current: `${other}/overview`,
    });
  });

  it('drops the project from a page left before the delete finished', async () => {
    const pane = openPane('/tasks/projects');
    await pane.open(`/tasks/projects/${deleted}/overview`);
    await pane.router.navigatePane(pane.pane, -1);

    await pane.forget(deleted);

    expect(pane.history()).toEqual({
      entries: ['tasks-projects'],
      current: 'tasks-projects',
    });
  });

  it('drops the project from the other splits too', async () => {
    const pane = openPane(`/tasks/projects/${deleted}/overview`);
    await pane.open('/tasks/projects');
    await pane.router.open(`/tasks/projects/${other}/overview`, {
      newPane: true,
      source: pane.pane,
    });
    const beside = pane.router.panes()[1]!;
    await pane.router.navigatePane(beside, `/tasks/projects/${deleted}/tasks`);

    await pane.leave(deleted, beside);

    expect(pane.history()).toEqual({
      entries: ['tasks-projects'],
      current: 'tasks-projects',
    });
    expect(pane.history(beside)).toEqual({
      entries: [`${other}/overview`],
      current: `${other}/overview`,
    });
  });
});

describe('deleted projects currently shown in parked tabs', () => {
  const deleted = '01992d2f-8444-7000-8000-0000000000d1';

  it.each([false, true])(
    'leaves the parked project with a prior page: %s',
    async (hasPrior) => {
      const app = openPane(
        hasPrior ? '/home' : `/tasks/projects/${deleted}/overview`
      );
      if (hasPrior) await app.open(`/tasks/projects/${deleted}/overview`);
      const parked = app.pane;
      await app.router.openLayout(
        app.router.layoutFromHref(`/tasks/projects/${deleted}/overview`)
      );
      const active = app.router.panes()[0]!;

      await app.leave(deleted, active);

      expect(app.router.panes()).toEqual([active]);
      expect(app.router.retainedPanes()).toContain(parked);
      expect(app.history(parked)).toEqual({
        entries: [hasPrior ? 'view-home' : 'tasks-projects'],
        current: hasPrior ? 'view-home' : 'tasks-projects',
      });
      await app.router.showLayout([parked]);
      expect(app.shown()).toEqual([hasPrior ? 'view-home' : 'tasks-projects']);
      expect(app.router.canGo(parked, -1)).toBe(false);
      expect(app.router.canGo(parked, 1)).toBe(false);
      expect(app.reachableAfterReload(deleted)).toEqual([]);
    }
  );

  it('uses the list rather than a forward page when nothing came before the parked project', async () => {
    const app = openPane(`/tasks/projects/${deleted}/overview`);
    await app.open('/home');
    await app.router.navigatePane(app.pane, -1);
    await app.router.openLayout(app.router.layoutFromHref('/tasks/projects'));
    const active = app.router.panes()[0]!;

    await app.forget(deleted);

    expect(app.router.panes()).toEqual([active]);
    expect(app.history().current).toBe('tasks-projects');
    expect(app.history().entries).not.toContain(`${deleted}/overview`);
  });
});

it('returns a parked deleted project to its previous project even when the active tab shows that project', async () => {
  const deleted = '01992d2f-8444-7000-8000-0000000000d1';
  const prior = '01992d2f-8444-7000-8000-0000000000d2';
  const app = openPane(`/tasks/projects/${prior}/overview`);
  await app.open(`/tasks/projects/${deleted}/overview`);
  await app.router.openLayout(
    app.router.layoutFromHref(`/tasks/projects/${prior}/overview`)
  );
  const active = app.router.panes()[0]!;

  await app.forget(deleted);

  expect(app.router.panes()).toEqual([active]);
  expect(app.history().current).toBe(`${prior}/overview`);
});
