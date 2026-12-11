import { leaveDeletedAgentSession } from '@app/features/block-agent/leave-deleted-agent-session';
import { crmPeopleSearch } from '@app/features/crm/crm-route';
import { leaveDeletedRecords } from '@app/features/crm/leave-deleted-records';
import { leaveDeletedTasks } from '@app/features/tasks-view/leave-deleted-tasks';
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
  agentsRoute,
  agentsViewRoute,
  appRoute,
  codersRoute,
  companiesRoute,
  crmPipelineRecordRoute,
  crmPipelineRoute,
  crmRecordRoute,
  driveFolderDocumentRoute,
  driveFolderRoute,
  driveRootDocumentRoute,
  driveSplitRoute,
  driveTabDocumentRoute,
  driveTabRoute,
  homeSplitRoute,
  legacyContentRoute,
  notFoundRoute,
  projectDetailRoute,
  projectTaskRoute,
  taskDetailRoute,
  tasksSplitRoute,
  tasksTimeRoute,
  tasksTimeTaskRoute,
} from '@app/routes/routes';
import { leaveDeletedMarkdownBlock } from '@block-md/leave-deleted-markdown-block';
import { createComputed, createRoot } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { fileDeleteRequest } from '../components/file-delete-request';
import { leaveDeletedEntry, showsDocument } from '../leave-deleted-entry';
import { leaveDeletedProject } from '../project-back-navigation';

const routes: SplitRoutes = {
  definitions: [
    {
      ...appRoute,
      children: [
        homeSplitRoute,
        agentsRoute,
        agentsViewRoute,
        codersRoute,
        {
          ...companiesRoute,
          children: [
            crmRecordRoute,
            { ...crmPipelineRoute, children: [crmPipelineRecordRoute] },
          ],
        },
        {
          ...driveSplitRoute,
          children: [
            { ...driveFolderRoute, children: [driveFolderDocumentRoute] },
            { ...driveTabRoute, children: [driveTabDocumentRoute] },
            driveRootDocumentRoute,
          ],
        },
        {
          ...tasksSplitRoute,
          children: [
            taskDetailRoute,
            { ...projectDetailRoute, children: [projectTaskRoute] },
            { ...tasksTimeRoute, children: [tasksTimeTaskRoute] },
          ],
        },
        legacyContentRoute,
        notFoundRoute,
      ],
    },
  ],
  defaultRoute: () => paneRoute({ id: 'view-home', params: {} }),
};

const deleted = '01992d2f-8444-7000-8000-0000000000d1';
const other = '01992d2f-8444-7000-8000-0000000000d2';

let disposeRouter: (() => void) | undefined;

afterEach(() => {
  disposeRouter?.();
  disposeRouter = undefined;
});

function describeEntry(entry: Entry) {
  const leaf = entry.location.route.matches.at(-1)!;
  const id =
    leaf.params.documentId ??
    leaf.params.taskId ??
    leaf.params.id ??
    leaf.params.recordId;
  return typeof id === 'string' ? `${leaf.id}:${id}` : leaf.id;
}

/** A split router at `url`, with the list each test's item belongs to. */
function openApp(url: string, list: string) {
  const browser = createMemoryHistory(url);
  const router = createRoot((dispose) => {
    disposeRouter = dispose;
    return createSplitRouter({
      routes,
      history: browser,
      paneStore: createMemoryPaneStore<Entry>(),
      policy: createTestPolicy().policy,
    });
  });
  const pane = router.panes()[0]!;
  const history = (of: PaneId = pane) => {
    const snapshot = router.history(of)!;
    return snapshot.entries.map(describeEntry);
  };
  const shown = () =>
    router.panes().map((of) => describeEntry(router.entry(of)!));
  return {
    router,
    browser,
    pane,
    history,
    shown,
    open: (path: string) => router.navigatePane(pane, path),
    /** Opens `path` in a new split beside the first, as a Shift-click does. */
    openBeside: async (path: string) => {
      await router.open(path, { newPane: true, source: pane });
      return router.panes()[1]!;
    },
    /** Deletes a document from the page a pane shows. */
    leave: (id: string, from: PaneId = pane) =>
      leaveDeletedEntry(router, showsDocument(router.routes, id), {
        pane: from,
        openList: () => router.navigatePane(from, list, { replace: true }),
      }),
    /** Browser Back or Forward, then whatever every pane shows. */
    traverse: async (direction: 'back' | 'forward') => {
      browser[direction]();
      await router.settled();
      return shown();
    },
  };
}

describe('leaving deleted CRM records', () => {
  const person = '01992d2f-8444-7000-8000-0000000000c1';

  it('returns past the people a deleted company took, to the record before them', async () => {
    const app = openApp('/companies', '/companies');
    await app.open(`/companies/company/${other}`);
    await app.open(`/companies/contact/${person}`);
    await app.open(`/companies/company/${deleted}`);

    await leaveDeletedRecords(app.router, {
      companies: [deleted],
      contacts: [person],
    });

    expect(app.history()).toEqual([
      'view-companies',
      `companies-record:${other}`,
    ]);
    expect(await app.traverse('forward')).toEqual([
      `companies-record:${other}`,
    ]);
  });

  it('drops a deleted person from the breadcrumbs of the record it returns to', async () => {
    const app = openApp('/companies', '/companies');
    const p = { type: 'contact' as const, id: person, name: 'P' };
    const x = { type: 'company' as const, id: other, name: 'X' };
    await app.router.navigatePane(app.pane, `/companies/contact/${person}`, {
      state: [p],
    });
    await app.router.navigatePane(app.pane, `/companies/company/${other}`, {
      state: [p, x],
    });
    // Its breadcrumb opens the person again.
    await app.router.navigatePane(app.pane, `/companies/contact/${person}`, {
      state: [p],
    });

    await leaveDeletedRecords(app.router, {
      companies: [],
      contacts: [person],
    });

    expect(app.history()).toEqual([
      'view-companies',
      `companies-record:${other}`,
    ]);
    expect(app.router.entry(app.pane)?.state).toEqual([x]);
  });

  it("returns a lone pipeline record to its pipeline, as the record's Back does", async () => {
    const pipeline = '01992d2f-8444-7000-8000-0000000000e1';
    const app = openApp(
      `/companies/pipeline/${pipeline}/company/${deleted}`,
      '/companies'
    );

    await leaveDeletedRecords(app.router, {
      companies: [deleted],
      contacts: [],
    });

    expect(app.history()).toEqual(['companies-pipeline']);
    expect(
      app.router.entry(app.pane)?.location.route.matches.at(-1)?.params
    ).toEqual({ pipelineId: pipeline });
  });

  it('shows People in a lone split nothing came before', async () => {
    const app = openApp(`/companies/contact/${person}`, '/companies');

    await leaveDeletedRecords(app.router, {
      companies: [],
      contacts: [person],
    });

    expect(app.history()).toEqual(['view-companies']);
    expect(app.router.entry(app.pane)?.location.search).toEqual(
      crmPeopleSearch
    );
  });

  it("closes a record's own page beside Customers, whatever the id's case", async () => {
    const app = openApp(`/companies/company/${other}`, '/companies');
    await app.openBeside(`/company/${deleted.toUpperCase()}`);

    await leaveDeletedRecords(app.router, {
      companies: [deleted],
      contacts: [],
    });

    expect(app.shown()).toEqual([`companies-record:${other}`]);
    expect(await app.traverse('back')).toEqual([`companies-record:${other}`]);
  });
});

describe('leaving a deleted document', () => {
  it('closes the split of a document nothing came before, leaving My Files beside it', async () => {
    const app = openApp('/drive', '/drive');
    const beside = await app.openBeside(`/drive/md/${deleted}`);

    await app.leave(deleted, beside);

    expect(app.shown()).toEqual(['drive']);
    expect(await app.traverse('back')).toEqual(['drive']);
    expect(await app.traverse('forward')).toEqual(['drive']);
  });

  it('returns to My Files for a document opened from it, out of reach of Back and Forward', async () => {
    const app = openApp('/drive', '/drive');
    await app.open(`/drive/md/${deleted}`);

    await app.leave(deleted);

    expect(app.history()).toEqual(['drive']);
    expect(await app.traverse('forward')).toEqual(['drive']);
  });

  it('opens My Files in a lone split nothing came before', async () => {
    const app = openApp(`/drive/md/${deleted}`, '/drive');

    await app.leave(deleted);

    expect(app.history()).toEqual(['drive']);
  });

  it('returns to the page before it, as Back does, when that is not a list', async () => {
    const app = openApp('/home', '/drive');
    await app.open(`/drive/md/${deleted}`);

    await app.leave(deleted);

    expect(app.history()).toEqual(['view-home']);
  });

  it('returns to the document before it and keeps that one', async () => {
    const app = openApp('/drive', '/drive');
    await app.open(`/drive/md/${other}`);
    await app.open(`/drive/md/${deleted}`);

    await app.leave(deleted);

    expect(app.history()).toEqual(['drive', `drive-document:${other}`]);
  });

  it('skips the same document opened by its link before', async () => {
    const app = openApp('/drive', '/drive');
    await app.open(`/md/${deleted}`);
    await app.open(`/drive/md/${deleted}`);

    await app.leave(deleted);

    expect(app.history()).toEqual(['drive']);
  });

  it('drops the document from the other splits too', async () => {
    const app = openApp(`/drive/md/${deleted}`, '/drive');
    await app.open('/drive');
    const beside = await app.openBeside(`/drive/md/${other}`);
    await app.router.navigatePane(beside, `/drive/md/${deleted}`);

    await app.leave(deleted, beside);

    expect(app.history()).toEqual(['drive']);
    expect(app.history(beside)).toEqual([`drive-document:${other}`]);
  });
});

describe('leaving a deleted task', () => {
  it('returns to the Tasks list it was opened from, out of reach of Back and Forward', async () => {
    const app = openApp('/tasks', '/tasks');
    await app.open(`/tasks/${deleted}`);

    await app.leave(deleted);

    expect(app.history()).toEqual(['view-tasks']);
    expect(await app.traverse('back')).toEqual(['view-tasks']);
    expect(await app.traverse('forward')).toEqual(['view-tasks']);
  });

  it.each(['/drive/task', '/tasks'])(
    'closes a task split opened at %s, leaving the Tasks list beside it',
    async (path) => {
      const app = openApp('/tasks', '/tasks');
      const beside = await app.openBeside(`${path}/${deleted}`);

      await app.leave(deleted, beside);

      expect(app.shown()).toEqual(['view-tasks']);
      expect(await app.traverse('back')).toEqual(['view-tasks']);
      expect(await app.traverse('forward')).toEqual(['view-tasks']);
    }
  );

  it('opens the Tasks list in a lone split nothing came before', async () => {
    const app = openApp(`/task/${deleted}`, '/tasks');

    await app.leave(deleted);

    expect(app.history()).toEqual(['view-tasks']);
  });
});

describe('leaving a deleted legacy markdown block', () => {
  it.each(['/md', '/task'])(
    'keeps the Home fallback for a direct %s link without reopening it from browser history',
    async (path) => {
      const app = openApp(`${path}/${deleted}`, '/home');

      await leaveDeletedMarkdownBlock(app.router, deleted, (options) =>
        app.router.navigatePane(app.pane, '/home', options)
      );

      expect(app.history()).toEqual(['view-home']);
      expect(app.browser.entries().map((entry) => entry.path)).toEqual([
        '/home',
      ]);
      expect(await app.traverse('back')).toEqual(['view-home']);
      expect(await app.traverse('forward')).toEqual(['view-home']);
    }
  );

  it('keeps the owning list destination and removes every alias of the deleted task', async () => {
    const app = openApp('/tasks', '/tasks');
    await app.open(`/tasks/${deleted}`);
    await app.open(`/task/${deleted}`);

    await leaveDeletedMarkdownBlock(app.router, deleted, (options) =>
      app.router.navigatePane(app.pane, '/tasks', options)
    );

    expect(app.history()).toEqual(['view-tasks', 'view-tasks']);
    expect(await app.traverse('back')).toEqual(['view-tasks']);
    expect(await app.traverse('forward')).toEqual(['view-tasks']);
  });
});

describe('deleting directly opened tasks', () => {
  it.each([
    ['/tasks', 'view-tasks'],
    ['/tasks/time/week/task', 'tasks-time'],
    ['/tasks/time/team/task', 'tasks-time'],
    [
      '/tasks/projects/01992d2f-8444-7000-8000-0000000000a1/tasks/task',
      'tasks-project',
    ],
  ])(
    'replaces a lone task at %s with its list, including browser history',
    async (path, expectedView) => {
      const list = path.endsWith('/task') ? path.slice(0, -5) : path;
      const app = openApp(`${path}/${deleted}`, list);

      await leaveDeletedTasks(app.router, [deleted]);

      expect(app.browser.entries().map((entry) => entry.path)).toEqual([list]);
      expect(app.shown()).toEqual([expectedView]);
      expect(await app.traverse('back')).toEqual([expectedView]);
      expect(await app.traverse('forward')).toEqual([expectedView]);
    }
  );

  it.each([
    '/tasks',
    '/tasks/time/week/task',
    '/tasks/time/team/task',
    '/tasks/projects/01992d2f-8444-7000-8000-0000000000a1/tasks/task',
  ])(
    'closes an empty-history task at %s deleted from another split',
    async (path) => {
      const app = openApp(`${path}/${deleted}`, '/tasks');
      await app.openBeside('/tasks');

      await leaveDeletedTasks(app.router, [deleted]);

      expect(app.shown()).toEqual(['view-tasks']);
      expect(await app.traverse('back')).toEqual(['view-tasks']);
      expect(await app.traverse('forward')).toEqual(['view-tasks']);
    }
  );

  it('closes a redirected phone task deleted from the list beside it', async () => {
    const app = openApp(`/task/${deleted}`, '/home');
    await app.openBeside('/tasks');

    await leaveDeletedTasks(app.router, [deleted]);

    expect(app.shown()).toEqual(['view-tasks']);
    expect(await app.traverse('back')).toEqual(['view-tasks']);
    expect(await app.traverse('forward')).toEqual(['view-tasks']);
  });

  it('replaces a lone legacy task with Home when nothing came before it', async () => {
    const app = openApp(`/task/${deleted}`, '/home');

    await leaveDeletedTasks(app.router, [deleted]);

    expect(app.history()).toEqual(['view-home']);
    expect(app.browser.entries().map((entry) => entry.path)).toEqual(['/home']);
    expect(await app.traverse('back')).toEqual(['view-home']);
    expect(await app.traverse('forward')).toEqual(['view-home']);
  });

  it('returns a deleted legacy task to its preceding list', async () => {
    const app = openApp('/tasks', '/home');
    await app.open(`/task/${deleted}`);

    await leaveDeletedTasks(app.router, [deleted]);

    expect(app.history()).toEqual(['view-tasks']);
    expect(app.shown()).toEqual(['view-tasks']);
    expect(await app.traverse('forward')).toEqual(['view-tasks']);
  });

  it('leaves a standalone document to its existing deletion handler', async () => {
    const app = openApp(`/md/${deleted}`, '/home');
    await app.openBeside('/tasks');

    await leaveDeletedTasks(app.router, [deleted]);

    expect(app.shown()).toEqual([`legacy-content:${deleted}`, 'view-tasks']);
  });

  it('returns to an earlier surviving task and keeps other open tasks', async () => {
    const app = openApp('/tasks', '/tasks');
    await app.open(`/tasks/${other}`);
    await app.open(`/tasks/${deleted}`);
    await app.openBeside('/tasks/time/week');

    await leaveDeletedTasks(app.router, [deleted]);

    expect(app.history()).toEqual(['view-tasks', `tasks-task:${other}`]);
    expect(app.shown()).toEqual([`tasks-task:${other}`, 'tasks-time']);
    expect(await app.traverse('forward')).toEqual([
      `tasks-task:${other}`,
      'tasks-time',
    ]);
  });
});

describe('leaving a deleted agent conversation', () => {
  it('keeps a newer conversation when deletion finishes after navigating away', async () => {
    const app = openApp('/agents', '/agents');
    await app.open(`/agents/${deleted}`);
    await app.open(`/agents/${other}`);

    await leaveDeletedAgentSession(app.router, deleted, app.pane);

    expect(app.shown()).toEqual([`agents:${other}`]);
    expect(app.history()).toEqual(['view-agents', `agents:${other}`]);
  });

  it('lets navigation already in flight finish before removing a deleted conversation', async () => {
    const app = openApp('/agents', '/agents');
    await app.open(`/agents/${deleted}`);
    let allow = (_allowed: boolean) => {};
    const guard = new Promise<boolean>((resolve) => {
      allow = resolve;
    });
    app.router.registerGuard(app.pane, 1, () => guard);
    const navigation = app.open('/home');
    expect(app.shown()).toEqual([`agents:${deleted}`]);

    const deletion = leaveDeletedAgentSession(app.router, deleted, app.pane);
    allow(true);
    await navigation;
    await deletion;

    expect(app.shown()).toEqual(['view-home']);
    expect(app.history()).toEqual(['view-agents', 'view-home']);
  });

  it('closes a fresh conversation split beside Agents without reopening it', async () => {
    const app = openApp('/agents', '/agents');
    const beside = await app.openBeside(`/agents/${deleted}`);

    await leaveDeletedAgentSession(app.router, deleted, beside);

    expect(app.shown()).toEqual(['view-agents']);
    expect(await app.traverse('back')).toEqual(['view-agents']);
    expect(await app.traverse('forward')).toEqual(['view-agents']);
  });

  it('returns to the surviving conversation before it and prunes its route aliases', async () => {
    const app = openApp('/agents', '/agents');
    await app.open(`/agents/${other}`);
    await app.open(`/coders/${deleted}`);
    await app.open(`/agents/${deleted}`);

    await leaveDeletedAgentSession(app.router, deleted, app.pane);

    expect(app.history()).toEqual(['view-agents', `agents:${other}`]);
    expect(app.shown()).toEqual([`agents:${other}`]);
    expect(await app.traverse('forward')).toEqual([`agents:${other}`]);
  });

  it.each(['/agents', '/coders', '/agent'])(
    'opens the composer for a lone direct conversation at %s',
    async (path) => {
      const app = openApp(`${path}/${deleted}`, '/agents');

      await leaveDeletedAgentSession(app.router, deleted, app.pane);

      expect(app.history()).toEqual(['view-agents']);
      expect(app.browser.entries().map((entry) => entry.path)).toEqual([
        '/agents',
      ]);
      expect(await app.traverse('back')).toEqual(['view-agents']);
      expect(await app.traverse('forward')).toEqual(['view-agents']);
    }
  );

  it('returns a standalone phone conversation to the page before it', async () => {
    const app = openApp('/home', '/agents');
    await app.open(`/agent/${deleted}`);

    await leaveDeletedAgentSession(app.router, deleted, app.pane);

    expect(app.history()).toEqual(['view-home']);
    expect(await app.traverse('forward')).toEqual(['view-home']);
  });
});

describe('agent deletion after adopting a session id', () => {
  it.each([false, true])(
    'cleans up the captured resolved session with later navigation: %s',
    async (navigateAway) => {
      const placeholder = '01992d2f-8444-7000-8000-0000000000a1';
      const app = openApp('/agents', '/agents');
      await app.open(`/agents/${placeholder}`);
      await app.router.rewriteCurrent(app.pane, `/agents/${deleted}`);
      const request = fileDeleteRequest(
        {
          type: 'agent_session',
          id: deleted,
          name: 'Conversation',
          ownerId: 'user-id',
          botId: 'bot-id',
          status: 'idle',
        },
        (id) => leaveDeletedAgentSession(app.router, id, app.pane),
        () => {
          throw new Error('Unexpected default fallback');
        },
        () => {
          throw new Error('Unexpected deletion failure');
        }
      );
      if (navigateAway) await app.open(`/agents/${other}`);

      await request.onFinish();

      expect(app.shown()).toEqual([
        navigateAway ? `agents:${other}` : 'view-agents',
      ]);
      expect(app.history()).toEqual(
        navigateAway ? ['view-agents', `agents:${other}`] : ['view-agents']
      );
      expect(
        (await app.traverse('forward')).some((entry) => entry.includes(deleted))
      ).toBe(false);
    }
  );
});

describe('deleted entries in parked tabs', () => {
  it.each([
    ['project', `/tasks/projects/${deleted}/overview`],
    ['document', `/drive/md/${deleted}`],
    ['task', `/tasks/${deleted}`],
    ['conversation', `/agents/${deleted}`],
  ])(
    'removes a %s from a parked pane before it resumes',
    async (kind, path) => {
      const app = openApp('/home', '/drive');
      await app.open(path);
      await app.open('/drive');
      const parked = app.pane;
      await app.router.openLayout(app.router.layoutFromHref(path));
      const active = app.router.panes()[0]!;
      const openList = () =>
        app.router.navigatePane(active, '/drive', { replace: true });
      if (kind === 'project') {
        await leaveDeletedProject(app.router, deleted, {
          pane: active,
          openProjects: openList,
        });
      } else if (kind === 'conversation') {
        await leaveDeletedAgentSession(app.router, deleted, active);
      } else {
        await leaveDeletedEntry(
          app.router,
          showsDocument(app.router.routes, deleted),
          {
            pane: active,
            openList,
          }
        );
      }

      expect(app.router.panes()).toEqual([active]);
      expect(app.history(parked)).toEqual(['view-home', 'drive']);
      await app.router.showLayout([parked]);
      await app.router.navigatePane(parked, -1);
      expect(app.shown()).toEqual(['view-home']);
      await app.router.navigatePane(parked, 1);
      expect(app.shown()).toEqual(['drive']);
      expect(
        (await app.traverse('back')).some((entry) => entry.includes(deleted))
      ).toBe(false);
      expect(
        (await app.traverse('forward')).some((entry) => entry.includes(deleted))
      ).toBe(false);
    }
  );
});

describe('deleted documents currently shown in parked tabs', () => {
  it.each([
    ['/md', 'view-home'],
    ['/drive/md', 'drive'],
  ])(
    'leaves the sole parked %s document on its list without activating another tab',
    async (prefix, expected) => {
      const app = openApp(`${prefix}/${deleted}`, '/drive');
      await app.router.openLayout(app.router.layoutFromHref('/home'));
      const active = app.router.panes()[0]!;

      await leaveDeletedMarkdownBlock(app.router, deleted, (options) =>
        app.router.navigatePane(active, '/home', options)
      );

      expect(app.router.panes()).toEqual([active]);
      expect(app.router.retainedPanes()).toContain(app.pane);
      expect(app.history()).toEqual([expected]);
      await app.router.showLayout([app.pane]);
      expect(app.shown()).toEqual([expected]);
      expect(app.router.canGo(app.pane, -1)).toBe(false);
      expect(app.router.canGo(app.pane, 1)).toBe(false);
    }
  );
});

describe('deleted tasks currently shown in parked tabs', () => {
  it.each([
    ['/tasks', 'view-tasks'],
    ['/tasks/time/week/task', 'tasks-time'],
    [`/tasks/projects/${other}/tasks/task`, 'tasks-project'],
    ['/task', 'view-home'],
  ])(
    'leaves the parked %s task on its parent list',
    async (prefix, expected) => {
      const app = openApp(`${prefix}/${deleted}`, '/tasks');
      const parent = prefix.includes('/projects/')
        ? `/tasks/projects/${other}/tasks`
        : '/home';
      await app.router.openLayout(app.router.layoutFromHref(parent));
      const active = app.router.panes()[0]!;

      await leaveDeletedTasks(app.router, [deleted]);

      expect(app.router.panes()).toEqual([active]);
      expect(app.router.retainedPanes()).toContain(app.pane);
      expect(app.history()).toEqual([expected]);
      expect(
        app.router.entry(app.pane)?.location.route.matches.at(-1)?.params
          .projectId
      ).toBe(prefix.includes('/projects/') ? other : undefined);
      await app.router.showLayout([app.pane]);
      expect(app.shown()).toEqual([expected]);
      expect(app.router.canGo(app.pane, -1)).toBe(false);
      expect(app.router.canGo(app.pane, 1)).toBe(false);
    }
  );
});

it('lets a newer parked-pane navigation finish while another deleted page is leaving', async () => {
  const app = openApp('/drive', '/drive');
  await app.open(`/drive/md/${deleted}`);
  const parked = app.pane;
  await app.router.openLayout(app.router.layoutFromHref('/home'));
  const active = app.router.panes()[0]!;
  await app.router.navigatePane(active, `/drive/md/${deleted}`);
  const leaving = Promise.withResolvers<boolean>();
  const leaveStarted = Promise.withResolvers<void>();
  app.router.registerGuard(active, 1, () => {
    leaveStarted.resolve();
    return leaving.promise;
  });
  const cleanup = leaveDeletedEntry(
    app.router,
    showsDocument(app.router.routes, deleted),
    [
      {
        pane: active,
        openList: () =>
          app.router.navigatePane(active, '/home', { replace: true }),
      },
      {
        pane: parked,
        openList: () =>
          app.router.navigatePane(parked, '/drive', { replace: true }),
      },
    ]
  );
  await leaveStarted.promise;
  const navigation = Promise.withResolvers<boolean>();
  const navigationStarted = Promise.withResolvers<void>();
  app.router.registerGuard(parked, 1, () => {
    navigationStarted.resolve();
    return navigation.promise;
  });
  const newer = app.router.navigatePane(parked, '/home');
  await navigationStarted.promise;
  const arrived = Promise.withResolvers<void>();
  const stop = createRoot((dispose) => {
    createComputed(() => {
      if (describeEntry(app.router.entry(active)!) === 'view-home')
        arrived.resolve();
    });
    return dispose;
  });
  leaving.resolve(true);
  try {
    await arrived.promise;
  } finally {
    stop();
  }
  navigation.resolve(true);
  expect(await newer).toMatchObject({ status: 'committed' });
  await cleanup;
  expect(app.history(parked)).toEqual(['drive', 'view-home']);
  expect(describeEntry(app.router.entry(parked)!)).toBe('view-home');
});

describe('deleted conversations currently shown in parked tabs', () => {
  it.each(['/agents', '/coders', '/agent'])(
    'keeps a sole parked %s pane on Agents even when Agents is active elsewhere',
    async (prefix) => {
      const app = openApp(`${prefix}/${deleted}`, '/agents');
      await app.router.openLayout(app.router.layoutFromHref('/agents'));
      const active = app.router.panes()[0]!;

      await leaveDeletedAgentSession(app.router, deleted, active);

      expect(app.router.panes()).toEqual([active]);
      expect(app.router.retainedPanes()).toContain(app.pane);
      expect(app.history()).toEqual(['view-agents']);
      await app.router.showLayout([app.pane]);
      expect(app.shown()).toEqual(['view-agents']);
      expect(app.router.canGo(app.pane, -1)).toBe(false);
      expect(app.router.canGo(app.pane, 1)).toBe(false);
      expect(
        (await app.traverse('back')).some((entry) => entry.includes(deleted))
      ).toBe(false);
      expect(
        (await app.traverse('forward')).some((entry) => entry.includes(deleted))
      ).toBe(false);
    }
  );

  it('closes an active split beside Agents while keeping a parked pane on Agents', async () => {
    const app = openApp(`/agents/${deleted}`, '/agents');
    await app.router.openLayout(app.router.layoutFromHref('/agents'));
    const listPane = app.router.panes()[0]!;
    await app.router.open(`/agents/${deleted}`, {
      newPane: true,
      source: listPane,
    });
    const active = app.router.panes()[1]!;

    await leaveDeletedAgentSession(app.router, deleted, active);

    expect(app.router.panes()).toEqual([listPane]);
    expect(app.shown()).toEqual(['view-agents']);
    expect(app.router.retainedPanes()).toContain(app.pane);
    expect(app.history(app.pane)).toEqual(['view-agents']);
    await app.router.showLayout([app.pane]);
    expect(app.shown()).toEqual(['view-agents']);
  });

  it('leaves multiple parked tabs showing the deleted conversation', async () => {
    const app = openApp(`/agents/${deleted}`, '/agents');
    await app.router.openLayout(
      app.router.layoutFromHref(`/coders/${deleted}`)
    );
    const secondParked = app.router.panes()[0]!;
    await app.router.openLayout(app.router.layoutFromHref('/agents'));
    const active = app.router.panes()[0]!;

    await leaveDeletedAgentSession(app.router, deleted, active);

    expect(app.router.panes()).toEqual([active]);
    expect(app.history(app.pane)).toEqual(['view-agents']);
    expect(app.history(secondParked)).toEqual(['view-agents']);
    await app.router.showLayout([secondParked]);
    expect(app.shown()).toEqual(['view-agents']);
  });

  it('leaves both the active pane and a parked pane showing the deleted conversation', async () => {
    const app = openApp(`/agents/${deleted}`, '/agents');
    await app.router.openLayout(
      app.router.layoutFromHref(`/agents/${deleted}`)
    );
    const active = app.router.panes()[0]!;

    await leaveDeletedAgentSession(app.router, deleted, active);

    expect(app.router.panes()).toEqual([active]);
    expect(app.shown()).toEqual(['view-agents']);
    expect(app.router.retainedPanes()).toContain(app.pane);
    expect(app.history(app.pane)).toEqual(['view-agents']);
    await app.router.showLayout([app.pane]);
    expect(app.shown()).toEqual(['view-agents']);
    expect(app.router.canGo(app.pane, -1)).toBe(false);
    expect(app.router.canGo(app.pane, 1)).toBe(false);
  });

  it('returns a parked conversation to the surviving conversation before it', async () => {
    const app = openApp(`/agents/${other}`, '/agents');
    await app.open(`/agents/${deleted}`);
    await app.router.openLayout(app.router.layoutFromHref(`/agents/${other}`));
    const active = app.router.panes()[0]!;

    await leaveDeletedAgentSession(app.router, deleted, active);

    expect(app.router.panes()).toEqual([active]);
    expect(app.history()).toEqual([`agents:${other}`]);
    await app.router.showLayout([app.pane]);
    expect(app.shown()).toEqual([`agents:${other}`]);
    expect(app.router.canGo(app.pane, 1)).toBe(false);
  });
});
