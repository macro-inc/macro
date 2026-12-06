import { afterEach, describe, expect, test } from 'bun:test';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
});

describe('Task.forPullRequest', () => {
  test('looks up the tasks a pull request references by its key', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        pullRequests: [
          {
            githubKey: 'macro-inc/macro/pull/12',
            taskIds: [
              '0198a4cc-e138-7670-a308-a6b766602710',
              '0198a4cc-e138-7670-a308-a6b766602711',
            ],
          },
        ],
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    const tasks = await macro.tasks.forPullRequest(
      'https://github.com/macro-inc/macro/pull/12#discussion',
    );

    expect(tasks.map((task) => task.id)).toEqual([
      '0198a4cc-e138-7670-a308-a6b766602710',
      '0198a4cc-e138-7670-a308-a6b766602711',
    ]);
    expect(requests).toHaveLength(1);
    expect(new URL(requests[0].url).pathname).toBe(
      '/documents/github_prs/tasks',
    );
    expect(await requests[0].json()).toEqual({
      githubKeys: ['macro-inc/macro/pull/12'],
    });
  });

  test('rejects URLs that are not GitHub pull requests', async () => {
    const macro = new Macro({ token: 'user-token' });
    await expect(
      macro.tasks.forPullRequest(
        'https://github.com/macro-inc/macro/issues/12',
      ),
    ).rejects.toThrow('Expected a GitHub pull request URL');
  });
});

describe('Task.slug', () => {
  function serveTaskAndTeams(
    requests: Request[],
    documentMetadata: Record<string, unknown>,
  ) {
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      const path = new URL(request.url).pathname;
      if (path === '/documents/0198a4cc-e138-7670-a308-a6b766602730') {
        return Response.json({
          data: {
            documentMetadata: {
              documentId: '0198a4cc-e138-7670-a308-a6b766602730',
              documentName: 'Fix imported timestamps',
              subType: 'task',
              ...documentMetadata,
            },
            userAccessLevel: 'owner',
          },
        });
      }
      if (path === '/team/user') {
        return Response.json([
          { id: '0198a4cc-e138-7670-a308-a6b7666027a1', slug: 'ENG' },
          { id: '0198a4cc-e138-7670-a308-a6b7666027a2', slug: 'DB' },
        ]);
      }
      return new Response(`unexpected ${path}`, { status: 404 });
    }) as typeof fetch;
    return new Macro({
      token: 'user-token',
      hosts: {
        storage: 'https://storage.example.test',
        auth: 'https://auth.example.test',
      },
    });
  }

  test("names the task by its team's slug and its number in that team", async () => {
    const requests: Request[] = [];
    const macro = serveTaskAndTeams(requests, {
      teamId: '0198a4cc-e138-7670-a308-a6b7666027a2',
      teamTaskId: 245,
    });

    const slug = await macro.tasks
      .byId('0198a4cc-e138-7670-a308-a6b766602730')
      .slug();

    expect(slug).toBe('DB-245');
    expect(requests.map((request) => new URL(request.url).host)).toEqual([
      'storage.example.test',
      'auth.example.test',
    ]);
  });

  test('is undefined for a task without a team number', async () => {
    const requests: Request[] = [];
    const macro = serveTaskAndTeams(requests, {});

    const slug = await macro.tasks
      .byId('0198a4cc-e138-7670-a308-a6b766602730')
      .slug();

    expect(slug).toBeUndefined();
    expect(requests).toHaveLength(1);
  });

  test("is undefined when the task's team is not one of the caller's", async () => {
    const requests: Request[] = [];
    const macro = serveTaskAndTeams(requests, {
      teamId: '0198a4cc-e138-7670-a308-a6b7666027a9',
      teamTaskId: 12,
    });

    const slug = await macro.tasks
      .byId('0198a4cc-e138-7670-a308-a6b766602730')
      .slug();

    expect(slug).toBeUndefined();
  });
});

describe('Task.create', () => {
  test('sends initiative, assignees and due date with the create', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602720',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    const task = await macro.tasks.create({
      name: 'Fix imported timestamps',
      initiative: macro.initiatives.byId(
        '01a1793c-85f8-7961-885a-1718b0f00de5',
      ),
      assignees: [macro.users.byId('macro|someone@example.test')],
      dueDate: new Date('2026-10-29T04:00:00.000Z'),
    });

    expect(task.id).toBe('0198a4cc-e138-7670-a308-a6b766602720');
    expect(requests).toHaveLength(1);
    expect(new URL(requests[0].url).pathname).toBe('/documents/create_task');
    expect(await requests[0].json()).toEqual({
      taskName: 'Fix imported timestamps',
      markdown: null,
      projectId: null,
      teamId: null,
      propertyValues: [
        {
          propertyId: '00000001-0000-0000-0000-000000000002',
          value: {
            type: 'select_option',
            option_id: '00000001-0000-0000-0002-000000000001',
          },
        },
        {
          propertyId: '00000001-0000-0000-0000-000000000001',
          value: {
            type: 'multi_entity_reference',
            references: [
              { entity_id: 'macro|someone@example.test', entity_type: 'USER' },
            ],
          },
        },
        {
          propertyId: '00000001-0000-0000-0000-000000000014',
          value: {
            type: 'entity_reference',
            reference: {
              entity_id: '01a1793c-85f8-7961-885a-1718b0f00de5',
              entity_type: 'INITIATIVE',
            },
          },
        },
        {
          propertyId: '00000001-0000-0000-0000-000000000004',
          value: { type: 'date', value: '2026-10-29T04:00:00.000Z' },
        },
      ],
    });
  });

  test('sends a start date as a whole day beside the due date', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602722',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    await macro.tasks.create({
      name: 'Plan the launch',
      assignees: [],
      dueDate: new Date('2026-11-27T08:00:00.000Z'),
      startDate: new Date('2026-11-23T08:00:00.000Z'),
    });

    expect((await requests[0].json()).propertyValues).toEqual([
      {
        propertyId: '00000001-0000-0000-0000-000000000002',
        value: {
          type: 'select_option',
          option_id: '00000001-0000-0000-0002-000000000001',
        },
      },
      {
        propertyId: '00000001-0000-0000-0000-000000000004',
        value: { type: 'date', value: '2026-11-27T08:00:00.000Z' },
      },
      {
        propertyId: '00000001-0000-0000-0000-000000000015',
        value: { type: 'date', value: '2026-11-23T08:00:00.000Z' },
      },
    ]);
  });

  test('sends both dates with their time of day when asked', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602722',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    await macro.tasks.create({
      name: 'Plan the launch',
      assignees: [],
      dueDate: new Date('2026-11-27T08:00:00.000Z'),
      startDate: new Date('2026-11-23T08:00:00.000Z'),
      withTimes: true,
    });

    expect((await requests[0].json()).propertyValues).toEqual([
      {
        propertyId: '00000001-0000-0000-0000-000000000002',
        value: {
          type: 'select_option',
          option_id: '00000001-0000-0000-0002-000000000001',
        },
      },
      {
        propertyId: '00000001-0000-0000-0000-000000000004',
        value: {
          type: 'date',
          value: '2026-11-27T08:00:00.000Z',
          has_time: true,
        },
      },
      {
        propertyId: '00000001-0000-0000-0000-000000000015',
        value: {
          type: 'date',
          value: '2026-11-23T08:00:00.000Z',
          has_time: true,
        },
      },
    ]);
  });

  test('sends a YYYY-MM-DD day as that date at midnight UTC', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602723',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    await macro.tasks.create({
      name: 'Plan the launch',
      assignees: [],
      dueDate: '2026-12-05',
      startDate: '2026-12-01',
    });

    expect((await requests[0].json()).propertyValues.slice(1)).toEqual([
      {
        propertyId: '00000001-0000-0000-0000-000000000004',
        value: { type: 'date', value: '2026-12-05T00:00:00.000Z' },
      },
      {
        propertyId: '00000001-0000-0000-0000-000000000015',
        value: { type: 'date', value: '2026-12-01T00:00:00.000Z' },
      },
    ]);
  });

  test('refuses a day that is not a YYYY-MM-DD date, or one given a time', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      requests.push(
        input instanceof Request ? input : new Request(input, init),
      );
      return Response.json({ documentId: 'unused' });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    for (const dueDate of [
      '2026-02-30',
      '12/05/2026',
      '2026-12-05T00:00:00Z',
    ]) {
      await expect(
        macro.tasks.create({ name: 'Plan', assignees: [], dueDate }),
      ).rejects.toThrow(/'YYYY-MM-DD' day/);
    }
    await expect(
      macro.tasks.create({
        name: 'Plan',
        assignees: [],
        dueDate: '2026-12-05',
        withTimes: true,
      }),
    ).rejects.toThrow(/withTimes/);
    expect(requests).toHaveLength(0);
  });

  test('assigns the creator when an initiative is given without assignees', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (new URL(request.url).pathname === '/user/me') {
        return Response.json({ user_id: 'macro|creator@example.test' });
      }
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602721',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: {
        auth: 'https://auth.example.test',
        storage: 'https://storage.example.test',
      },
    });

    await macro.tasks.create({
      name: 'Default the agent selector to Auto',
      initiative: macro.initiatives.byId(
        '01a17930-ca75-7cd0-97e5-233140b4e491',
      ),
    });

    expect(requests.map((request) => new URL(request.url).pathname)).toEqual([
      '/user/me',
      '/documents/create_task',
    ]);
    expect((await requests[1].json()).propertyValues).toEqual([
      {
        propertyId: '00000001-0000-0000-0000-000000000002',
        value: {
          type: 'select_option',
          option_id: '00000001-0000-0000-0002-000000000001',
        },
      },
      {
        propertyId: '00000001-0000-0000-0000-000000000001',
        value: {
          type: 'multi_entity_reference',
          references: [
            { entity_id: 'macro|creator@example.test', entity_type: 'USER' },
          ],
        },
      },
      {
        propertyId: '00000001-0000-0000-0000-000000000014',
        value: {
          type: 'entity_reference',
          reference: {
            entity_id: '01a17930-ca75-7cd0-97e5-233140b4e491',
            entity_type: 'INITIATIVE',
          },
        },
      },
    ]);
  });

  test('sets the agent before the initiative and assigns the person, never the agent', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (new URL(request.url).pathname === '/user/me') {
        return Response.json({ user_id: 'macro|creator@example.test' });
      }
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602723',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: {
        auth: 'https://auth.example.test',
        storage: 'https://storage.example.test',
      },
    });

    await macro.tasks.create({
      name: 'Triage the import errors',
      agent: macro.agents.byId('01a1793c-85f8-7961-885a-1718b0f0a9e1'),
      initiative: macro.initiatives.byId(
        '01a1793c-85f8-7961-885a-1718b0f00de5',
      ),
    });

    expect(requests.map((request) => new URL(request.url).pathname)).toEqual([
      '/user/me',
      '/documents/create_task',
    ]);
    const ids = (
      (await requests[1].json()).propertyValues as {
        propertyId: string;
        value: unknown;
      }[]
    ).map((value) => [value.propertyId, value.value]);
    expect(ids).toEqual([
      [
        '00000001-0000-0000-0000-000000000002',
        {
          type: 'select_option',
          option_id: '00000001-0000-0000-0002-000000000001',
        },
      ],
      [
        '00000001-0000-0000-0000-000000000001',
        {
          type: 'multi_entity_reference',
          references: [
            { entity_id: 'macro|creator@example.test', entity_type: 'USER' },
          ],
        },
      ],
      [
        '00000001-0000-0000-0000-000000000017',
        {
          type: 'entity_reference',
          reference: {
            entity_id: 'bot|01a1793c-85f8-7961-885a-1718b0f0a9e1',
            entity_type: 'USER',
          },
        },
      ],
      [
        '00000001-0000-0000-0000-000000000014',
        {
          type: 'entity_reference',
          reference: {
            entity_id: '01a1793c-85f8-7961-885a-1718b0f00de5',
            entity_type: 'INITIATIVE',
          },
        },
      ],
    ]);
  });

  test('a bot acting for nobody assigns nobody, never itself', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602724',
      });
    }) as typeof fetch;
    const macro = new Macro({
      auth: { type: 'bot', token: 'mbot_test' },
      hosts: { storage: 'https://storage.example.test' },
    });

    await macro.tasks.create({
      name: 'Summarize the week',
      initiative: macro.initiatives.byId(
        '01a1793c-85f8-7961-885a-1718b0f00de5',
      ),
    });

    expect(requests.map((request) => new URL(request.url).pathname)).toEqual([
      '/documents/create_task',
    ]);
    const ids = (
      (await requests[0].json()).propertyValues as { propertyId: string }[]
    ).map((value) => value.propertyId);
    expect(ids).toEqual([
      '00000001-0000-0000-0000-000000000002',
      '00000001-0000-0000-0000-000000000014',
    ]);
  });

  test('keeps the service defaults when no properties are given', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602722',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    await macro.tasks.create({ name: 'Plain task' });

    expect(requests).toHaveLength(1);
    expect((await requests[0].json()).propertyValues).toBeNull();
  });

  test.each([
    undefined,
    false,
    true,
  ])('preserves the caller sharing choice %s without supplying a default', async (shareWithTeam) => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        documentId: '0198a4cc-e138-7670-a308-a6b766602722',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    await macro.tasks.create({ name: 'Plain task', shareWithTeam });

    expect(requests).toHaveLength(1);
    const body = await requests[0].json();
    expect(body.shareWithTeam).toBe(shareWithTeam);
    expect(Object.hasOwn(body, 'shareWithTeam')).toBe(
      shareWithTeam !== undefined,
    );
  });
});

describe('Task.summaries', () => {
  test('reads many task names in one request, in the order given', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        previews: [
          {
            type: 'access',
            document_id: '0198a4cc-e138-7670-a308-a6b766602731',
            document_name: 'Second task',
            owner: 'macro|owner@example.test',
            updated_at: '2026-10-27T10:00:00Z',
            sub_type: { type: 'task', is_completed: true },
          },
          {
            type: 'does_not_exist',
            document_id: '0198a4cc-e138-7670-a308-a6b766602732',
          },
          {
            type: 'access',
            document_id: '0198a4cc-e138-7670-a308-a6b766602730',
            document_name: 'First task',
            owner: 'macro|owner@example.test',
            updated_at: null,
            sub_type: { type: 'task', is_completed: false },
          },
        ],
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    const summaries = await macro.tasks.summaries([
      macro.tasks.byId('0198a4cc-e138-7670-a308-a6b766602730'),
      macro.tasks.byId('0198a4cc-e138-7670-a308-a6b766602731'),
      macro.tasks.byId('0198a4cc-e138-7670-a308-a6b766602732'),
    ]);

    expect(
      summaries.map((summary) => ({
        id: summary.task.id,
        name: summary.name,
        owner: summary.owner.id,
        updatedAt: summary.updatedAt,
        completed: summary.completed,
      })),
    ).toEqual([
      {
        id: '0198a4cc-e138-7670-a308-a6b766602730',
        name: 'First task',
        owner: 'macro|owner@example.test',
        updatedAt: undefined,
        completed: false,
      },
      {
        id: '0198a4cc-e138-7670-a308-a6b766602731',
        name: 'Second task',
        owner: 'macro|owner@example.test',
        updatedAt: '2026-10-27T10:00:00Z',
        completed: true,
      },
    ]);
    expect(requests).toHaveLength(1);
    expect(new URL(requests[0].url).pathname).toBe('/documents/preview');
    expect(await requests[0].json()).toEqual({
      document_ids: [
        '0198a4cc-e138-7670-a308-a6b766602730',
        '0198a4cc-e138-7670-a308-a6b766602731',
        '0198a4cc-e138-7670-a308-a6b766602732',
      ],
    });
  });
});

describe('InitiativeNamespace.summaries', () => {
  test('returns every initiative name from the one list request', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        initiatives: [
          {
            id: '01a17930-ca75-7cd0-97e5-233140b4e491',
            name: 'Agents',
            updatedAt: '2026-10-27T10:00:00Z',
          },
          {
            id: '01a1793c-85f8-7961-885a-1718b0f00de5',
            name: 'Document Editing',
            updatedAt: '2026-10-26T10:00:00Z',
          },
        ],
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    const summaries = await macro.initiatives.summaries();

    expect(
      summaries.map((summary) => [summary.initiative.id, summary.name]),
    ).toEqual([
      ['01a17930-ca75-7cd0-97e5-233140b4e491', 'Agents'],
      ['01a1793c-85f8-7961-885a-1718b0f00de5', 'Document Editing'],
    ]);
    expect(requests).toHaveLength(1);
    expect(new URL(requests[0].url).pathname).toBe('/initiatives');
  });
});

describe('TaskTemplate default titles', () => {
  test('creates a task title independently of the template name', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        id: '0198a4cc-e138-7670-a308-a6b766602740',
        name: 'Weekly review',
        revision: 1,
        configuration: {
          title: 'Review outstanding work',
          propertyIds: [],
          defaults: [],
          descriptionMarkdown: 'Review checklist',
        },
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const template = await macro.taskTemplates.create({
      name: 'Weekly review',
      title: 'Review outstanding work',
      descriptionMarkdown: 'Review checklist',
    });
    expect(await template.name()).toBe('Weekly review');
    expect(await template.title()).toBe('Review outstanding work');
    expect(requests).toHaveLength(1);
    expect(await requests[0].json()).toMatchObject({
      name: 'Weekly review',
      configuration: { title: 'Review outstanding work' },
    });
  });

  test('retains the saved title during property updates and supports clearing it', async () => {
    const requests: Request[] = [];
    let record = {
      id: '0198a4cc-e138-7670-a308-a6b766602740',
      name: 'Weekly review',
      revision: 1,
      configuration: {
        title: 'Review outstanding work',
        propertyIds: ['priority'],
        defaults: [],
        descriptionMarkdown: 'Review checklist',
      },
    };
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (request.method === 'PUT') {
        const body = await request.json();
        record = { ...record, ...body, revision: record.revision + 1 };
      }
      return Response.json(record);
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const template = macro.taskTemplates.byId(record.id);
    await template.update({ properties: [] });
    expect(await template.title()).toBe('Review outstanding work');
    await template.update({ title: '' });
    expect(await template.title()).toBe('');
    const writes = requests.filter((request) => request.method === 'PUT');
    expect(await writes[0].json()).toMatchObject({
      revision: 1,
      configuration: { title: 'Review outstanding work', propertyIds: [] },
    });
    expect(await writes[1].json()).toMatchObject({
      revision: 2,
      configuration: {
        title: '',
        propertyIds: [],
        descriptionMarkdown: 'Review checklist',
      },
    });
  });

  test('reads an existing template without a task title', async () => {
    globalThis.fetch = Object.assign(
      async () =>
        Response.json({
          id: '0198a4cc-e138-7670-a308-a6b766602740',
          name: 'Untitled tasks',
          revision: 1,
          configuration: { propertyIds: [], descriptionMarkdown: '' },
        }),
      { preconnect: originalFetch.preconnect },
    );
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    expect(
      await macro.taskTemplates
        .byId('0198a4cc-e138-7670-a308-a6b766602740')
        .title(),
    ).toBeUndefined();
  });
});

describe('TaskTemplate task sharing', () => {
  test.each([
    true,
    false,
    undefined,
  ])('creates and reads sharing %s independently of template ownership', async (sharing) => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      const body = await request.json();
      return Response.json({
        id: '0198a4cc-e138-7670-a308-a6b766602740',
        ...body,
        revision: 1,
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const template = await macro.taskTemplates.create({
      name: 'Reusable task',
      shareWithTeam: sharing,
    });
    expect(await template.shareWithTeam()).toBe(sharing);
    const body = await requests[0].json();
    expect(body.teamId).toBeUndefined();
    expect(body.configuration.shareWithTeam).toBe(sharing);
    expect(Object.hasOwn(body.configuration, 'shareWithTeam')).toBe(
      sharing !== undefined,
    );
  });

  test.each([
    true,
    false,
    undefined,
  ])('retains sharing %s on property updates and accepts an explicit replacement', async (sharing) => {
    const requests: Request[] = [];
    let record = {
      id: '0198a4cc-e138-7670-a308-a6b766602740',
      name: 'Reusable task',
      teamId: '0198a4cc-e138-7670-a308-a6b766602741',
      revision: 1,
      configuration: {
        shareWithTeam: sharing,
        propertyIds: ['priority'],
        defaults: [],
        descriptionMarkdown: '',
      },
    };
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (request.method === 'PUT') {
        const body = await request.json();
        record = { ...record, ...body, revision: record.revision + 1 };
      }
      return Response.json(record);
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const template = macro.taskTemplates.byId(record.id);
    await template.update({ properties: [] });
    expect(await template.shareWithTeam()).toBe(sharing);
    const replacement = sharing === false;
    await template.update({ shareWithTeam: replacement });
    expect(await template.shareWithTeam()).toBe(replacement);
    await template.update({ properties: [] });
    expect(await template.shareWithTeam()).toBe(replacement);
    await template.update({ name: 'Renamed template' });
    expect(await template.shareWithTeam()).toBe(replacement);
    const writes = requests.filter((request) => request.method === 'PUT');
    expect((await writes[0].json()).configuration.shareWithTeam).toBe(sharing);
    for (const request of writes.slice(1))
      expect((await request.json()).configuration.shareWithTeam).toBe(
        replacement,
      );
    expect(record.teamId).toBe('0198a4cc-e138-7670-a308-a6b766602741');
  });
});

describe('Task.findSimilar', () => {
  test('sends the title and body as the similarity search input', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      return Response.json({
        results: [
          {
            taskId: '0198a4cc-e138-7670-a308-a6b766602710',
            taskName: 'Fix the login redirect',
            vectorScore: 0.92,
          },
        ],
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });

    const similar = await macro.tasks.findSimilar({
      title: 'Login redirect loops',
      body: 'Signing in sends you back to the login page.',
    });

    expect(requests).toHaveLength(1);
    expect(await requests[0].json()).toEqual({
      taskName: 'Login redirect loops',
      markdown: 'Signing in sends you back to the login page.',
    });
    expect(similar.map((match) => [match.task.id, match.name])).toEqual([
      ['0198a4cc-e138-7670-a308-a6b766602710', 'Fix the login redirect'],
    ]);
  });

  test('refuses the create-style keys and names the ones it takes', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      requests.push(
        input instanceof Request ? input : new Request(input, init),
      );
      return Response.json({ results: [] });
    }) as typeof fetch;
    const macro = new Macro({ token: 'user-token' });

    await expect(
      macro.tasks.findSimilar({
        name: 'Login redirect loops',
        markdown: 'Signing in sends you back to the login page.',
      } as unknown as { title: string }),
    ).rejects.toThrow(
      'tasks.findSimilar does not take `name`, `markdown`; its options are `title`, `body`.',
    );
    expect(requests).toHaveLength(0);
  });

  test('refuses a missing title and a missing options object', async () => {
    const macro = new Macro({ token: 'user-token' });

    await expect(
      macro.tasks.findSimilar({} as unknown as { title: string }),
    ).rejects.toThrow('tasks.findSimilar needs `title`');
    await expect(
      macro.tasks.findSimilar(undefined as unknown as { title: string }),
    ).rejects.toThrow(
      'tasks.findSimilar takes an options object, { title, body }.',
    );
  });
});

describe('Task.create options', () => {
  test('refuses the similarity-search keys and names the ones it takes', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      requests.push(
        input instanceof Request ? input : new Request(input, init),
      );
      return Response.json({ documentId: 'task-1' });
    }) as typeof fetch;
    const macro = new Macro({ token: 'user-token' });

    await expect(
      macro.tasks.create({
        title: 'Login redirect loops',
        body: 'Signing in sends you back to the login page.',
      } as unknown as { name: string }),
    ).rejects.toThrow(
      'tasks.create does not take `title`, `body`; its options are `name`, `markdown`, `project`, `initiative`, `assignees`, `agent`, `dueDate`, `startDate`, `withTimes`, `team`, `shareWithTeam`.',
    );
    expect(requests).toHaveLength(0);
  });
});

describe('TaskTemplate date defaults', () => {
  test('sends tagged calendar defaults and preserves them across property updates', async () => {
    const requests: Request[] = [];
    let record = {
      id: '0198a4cc-e138-7670-a308-a6b766602740',
      name: 'Dated task',
      revision: 1,
      configuration: {},
    };
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (request.method === 'POST' || request.method === 'PUT')
        record = { ...record, ...(await request.json()) };
      return Response.json(record);
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const dates = {
      start: { type: 'fixed' as const, date: '2026-12-01' },
      due: { type: 'relative' as const, days: 14 },
    };
    const template = await macro.taskTemplates.create({
      name: 'Dated task',
      dates,
    });
    expect(await template.dates()).toEqual(dates);
    await template.update({ properties: [] });
    expect(await template.dates()).toEqual(dates);
    await template.update({ dates: { start: null, due: null } });
    expect(await template.dates()).toEqual({ start: null, due: null });
    expect((await requests[0].json()).configuration.dates).toEqual(dates);
  });
});

describe('Agent field', () => {
  function serveProperties(requests: Request[], agentId?: string) {
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      const path = new URL(request.url).pathname;
      if (path.startsWith('/documents/')) {
        return Response.json({
          data: {
            documentMetadata: {
              documentId: '0198a4cc-e138-7670-a308-a6b766602730',
              documentName: 'Fix imported timestamps',
              subType: 'task',
            },
            userAccessLevel: 'owner',
          },
        });
      }
      if (request.method === 'GET') {
        return Response.json({
          properties: agentId
            ? [
                {
                  definition: { id: '00000001-0000-0000-0000-000000000017' },
                  property: {},
                  value: {
                    type: 'EntityReference',
                    value: [{ entity_id: agentId, entity_type: 'USER' }],
                  },
                },
              ]
            : [],
        });
      }
      return new Response(null, { status: 204 });
    }) as typeof fetch;
    return new Macro({
      token: 'user-token',
      hosts: {
        storage: 'https://storage.example.test',
        properties: 'https://properties.example.test',
      },
    });
  }

  test("reads a task's agent from its Agent field", async () => {
    const macro = serveProperties(
      [],
      'bot|01a1793c-85f8-7961-885a-1718b0f0a9e1',
    );
    const agent = await macro.tasks
      .byId('0198a4cc-e138-7670-a308-a6b766602730')
      .agent();
    expect(agent?.id).toBe('01a1793c-85f8-7961-885a-1718b0f0a9e1');
  });

  test('a task without an agent reads none', async () => {
    const macro = serveProperties([]);
    expect(
      await macro.tasks.byId('0198a4cc-e138-7670-a308-a6b766602730').agent(),
    ).toBeUndefined();
  });

  test("sets and clears an initiative's agent through its Agent field", async () => {
    const requests: Request[] = [];
    const macro = serveProperties(requests);
    const initiative = macro.initiatives.byId(
      '01a1793c-85f8-7961-885a-1718b0f00de5',
    );

    await initiative.setAgent(
      macro.agents.byId('01a1793c-85f8-7961-885a-1718b0f0a9e1'),
    );
    await initiative.setAgent(null);

    expect(
      requests.map((request) => new URL(request.url).pathname.split('/').pop()),
    ).toEqual([
      '00000001-0000-0000-0000-000000000017',
      '00000001-0000-0000-0000-000000000017',
    ]);
    expect(await requests[0].json()).toEqual({
      value: {
        type: 'entity_reference',
        reference: {
          entity_id: 'bot|01a1793c-85f8-7961-885a-1718b0f0a9e1',
          entity_type: 'USER',
        },
      },
    });
    expect(await requests[1].json()).toEqual({ value: null });
  });
});
