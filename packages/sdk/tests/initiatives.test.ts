import { afterEach, describe, expect, test } from 'bun:test';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;
const host = 'https://storage.example.test';
const initiativeId = '01a17930-ca75-7cd0-97e5-233140b4e491';
const otherId = '01a1793c-85f8-7961-885a-1718b0f00de5';
const rootId = '01a19e94-0140-7500-b685-6089ecb38db1';
const replyId = '01a19e94-0140-7500-b685-6089ecb38db2';
const userId = 'macro|owner@macro.com';

afterEach(() => {
  globalThis.fetch = originalFetch;
});

function serve(handler: (request: Request) => Response | Promise<Response>) {
  const requests: Request[] = [];
  globalThis.fetch = (async (input, init) => {
    const request = input instanceof Request ? input : new Request(input, init);
    requests.push(request.clone());
    return handler(request);
  }) as typeof fetch;
  return requests;
}

function macro() {
  return new Macro({ token: 'user-token', hosts: { storage: host } });
}

function row(id: string, name: string) {
  return {
    id,
    name,
    updatedAt: '2026-11-01T10:00:00Z',
    userAccessLevel: 'edit',
    properties: {
      status: '00000001-0000-0000-0002-000000000002',
      priority: null,
      assignees: [userId],
      startDate: '2026-11-23T00:00:00Z',
      dueDate: '2026-11-30T00:00:00Z',
      completed: false,
    },
    taskCount: 4,
    completedTaskCount: 1,
  };
}

function message(content: string, threadId: string | null = null) {
  return {
    id: threadId ? replyId : rootId,
    parent: { type: 'initiative', id: initiativeId },
    sender_id: userId,
    content,
    thread_id: threadId,
    created_at: '2026-11-01T10:00:00Z',
    updated_at: '2026-11-01T10:00:00Z',
    deleted_at: null,
  };
}

describe('initiatives.list', () => {
  test('sends the filters on every page and maps rows to named properties', async () => {
    const requests = serve((request) => {
      const cursor = new URL(request.url).searchParams.get('cursor');
      return Response.json(
        cursor
          ? { initiatives: [row(otherId, 'Editing')], nextCursor: null }
          : { initiatives: [row(initiativeId, 'Agents')], nextCursor: 'p2' },
      );
    });

    const listings = [];
    for await (const listing of macro().initiatives.list({
      status: 'in_progress',
      priority: 'high',
      assignee: macro().users.byId(userId),
      dueBefore: new Date('2026-12-01T00:00:00Z'),
      sort: 'due',
    }))
      listings.push(listing);

    expect(
      listings.map((listing) => [
        listing.initiative.id,
        listing.name,
        listing.status,
        listing.priority,
        listing.assignees.map((user) => user.id),
        listing.startDate,
        listing.dueDate,
        listing.taskCount,
        listing.completedTaskCount,
      ]),
    ).toEqual([
      [
        initiativeId,
        'Agents',
        'in_progress',
        undefined,
        [userId],
        '2026-11-23T00:00:00Z',
        '2026-11-30T00:00:00Z',
        4,
        1,
      ],
      [
        otherId,
        'Editing',
        'in_progress',
        undefined,
        [userId],
        '2026-11-23T00:00:00Z',
        '2026-11-30T00:00:00Z',
        4,
        1,
      ],
    ]);
    const urls = requests.map((request) => new URL(request.url));
    expect(urls.map((url) => url.pathname)).toEqual([
      '/initiatives/page',
      '/initiatives/page',
    ]);
    for (const url of urls)
      expect(url.searchParams.get('status')).toBe(
        '00000001-0000-0000-0002-000000000002',
      );
    expect(Object.fromEntries(urls[1]?.searchParams ?? [])).toEqual({
      status: '00000001-0000-0000-0002-000000000002',
      priority: '00000001-0000-0000-0003-000000000003',
      assignee: userId,
      dueBefore: '2026-12-01T00:00:00.000Z',
      sort: 'due',
      cursor: 'p2',
    });
  });

  test("filters on and reads each project's agent", async () => {
    const agentId = '01a1793c-85f8-7961-885a-1718b0f0a9e1';
    const requests = serve(() =>
      Response.json({
        initiatives: [
          {
            ...row(initiativeId, 'Agents'),
            properties: {
              ...row(initiativeId, '').properties,
              agent: `bot|${agentId}`,
            },
          },
          row(otherId, 'Editing'),
        ],
        nextCursor: null,
      }),
    );

    const listings = [];
    for await (const listing of macro().initiatives.list({
      agent: macro().agents.byId(agentId),
    }))
      listings.push(listing);

    expect(listings.map((listing) => listing.agent?.id)).toEqual([
      agentId,
      undefined,
    ]);
    expect(new URL(requests[0].url).searchParams.get('agent')).toBe(
      `bot|${agentId}`,
    );
  });

  test('rejects an option the SDK does not know', async () => {
    serve(() =>
      Response.json({
        initiatives: [
          {
            ...row(initiativeId, 'Agents'),
            properties: {
              ...row(initiativeId, 'Agents').properties,
              status: 'x',
            },
          },
        ],
        nextCursor: null,
      }),
    );
    const listings = macro().initiatives.list();
    await expect(listings.next()).rejects.toThrow('Unknown Status option x');
  });
});

describe('Initiative', () => {
  test('description reads the markdown', async () => {
    const requests = serve(() => Response.json({ markdown: '## Goals' }));

    await expect(
      macro().initiatives.byId(initiativeId).description(),
    ).resolves.toBe('## Goals');
    expect(new URL(requests[0]?.url ?? '').pathname).toBe(
      `/initiatives/${initiativeId}/description`,
    );
  });

  test('discussion comments list, post and reply through message routes', async () => {
    const path = `/messages/initiative/${initiativeId}`;
    const root = message('Kickoff notes');
    const reply = message('Sounds good', rootId);
    const state = {
      root_id: rootId,
      resolved: false,
      owner_id: userId,
      created_at: '2026-11-01T10:00:00Z',
      updated_at: '2026-11-01T10:00:00Z',
    };
    const requests = serve(async (request) => {
      const url = new URL(request.url);
      if (url.pathname === `${path}/threads/${rootId}`)
        return Response.json({ state, root, replies: [reply] });
      if (url.pathname === path && request.method === 'GET')
        return Response.json({
          items: [{ ...root, reply_count: 1 }],
          next_cursor: null,
        });
      if (url.pathname === path && request.method === 'POST') {
        const body = await request.json();
        return Response.json(body.thread_id ? reply : root);
      }
      return new Response(null, { status: 404 });
    });
    const initiative = macro().initiatives.byId(initiativeId);

    const threads = await initiative.comments();
    expect(
      threads[0]?.comments.map((comment) => [comment.id, comment.parent]),
    ).toEqual([
      [rootId, { type: 'initiative', id: initiativeId }],
      [replyId, { type: 'initiative', id: initiativeId }],
    ]);
    await expect(threads[0]?.comments[1]?.text()).resolves.toBe('Sounds good');

    const created = await initiative.comment('Kickoff notes');
    await created.reply('Sounds good');

    const writes = requests.filter((request) => request.method === 'POST');
    expect(writes.map((request) => new URL(request.url).pathname)).toEqual([
      path,
      path,
    ]);
    expect(await writes[1]?.json()).toMatchObject({
      content: 'Sounds good',
      thread_id: rootId,
    });
  });
});

describe('Project templates', () => {
  test('list collects full pages with the same team filter and stops on a short page', async () => {
    const macro = new Macro({ token: 'user-token', hosts: { storage: host } });
    const team = macro.teams.byId('00000000-0000-0000-0000-000000000001');
    const records = Array.from({ length: 102 }, (_, index) => ({
      id: `00000000-0000-0000-0000-${String(index + 1).padStart(12, '0')}`,
      name: `Template ${index + 1}`,
      revision: 1,
      canManage: true,
      configuration: { propertyIds: [], descriptionMarkdown: '' },
    }));
    const requests = serve((request) => {
      const after = new URL(request.url).searchParams.get('after');
      return Response.json(after ? records.slice(100) : records.slice(0, 100));
    });

    const templates = await macro.projectTemplates.list({ team });

    expect(templates.map((template) => template.id)).toEqual(
      records.map((record) => record.id),
    );
    expect(
      requests.map((request) => new URL(request.url).searchParams.get('after')),
    ).toEqual([null, records[99].id]);
    expect(
      requests.map((request) =>
        new URL(request.url).searchParams.get('teamId'),
      ),
    ).toEqual([team.id, team.id]);
  });

  test('list stops without duplicating a repeated full page cursor', async () => {
    const records = Array.from({ length: 100 }, (_, index) => ({
      id: `00000000-0000-0000-0000-${String(index + 1).padStart(12, '0')}`,
      name: `Template ${index + 1}`,
      revision: 1,
      canManage: true,
      configuration: { propertyIds: [], descriptionMarkdown: '' },
    }));
    const requests = serve(() => Response.json(records));

    const templates = await macro().projectTemplates.list();

    expect(templates.map((template) => template.id)).toEqual(
      records.map((record) => record.id),
    );
    expect(requests.length).toBe(2);
    expect(new URL(requests[1].url).searchParams.get('after')).toBe(
      records[99].id,
    );
  });

  test('create, list and update preserve date rules, references and observed revision', async () => {
    const requests: Request[] = [];
    let record = {
      id: 'template-id',
      name: 'Planning',
      revision: 1,
      canManage: true,
      configuration: {
        title: 'Launch',
        dates: {
          start: { type: 'fixed', date: '2026-12-01' },
          due: { type: 'relative', days: 7 },
        },
        propertyIds: [],
        descriptionMarkdown: '',
        starterTasks: [],
      },
    };
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (request.method === 'POST' || request.method === 'PUT') {
        record = {
          ...record,
          ...(await request.json()),
          revision:
            request.method === 'PUT' ? record.revision + 1 : record.revision,
        };
      }
      return Response.json(
        request.method === 'GET' &&
          new URL(request.url).pathname === '/project_templates'
          ? [record]
          : record,
      );
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const template = await macro.projectTemplates.create({
      name: 'Planning',
      idempotencyKey: 'retry-id',
      title: 'Launch',
      dates: {
        start: { type: 'fixed', date: '2026-12-01' },
        due: { type: 'relative', days: 7 },
      },
      starterTasks: [
        {
          assignee: { kind: 'person', user: macro.users.byId('user-id') },
          agent: macro.agents.byId('01a1793c-85f8-7961-885a-1718b0f0a9e1'),
          taskTemplate: macro.taskTemplates.byId('task-template-id'),
          configuration: {
            title: 'First',
            properties: [],
            descriptionMarkdown: '',
            dates: { due: null },
          },
        },
      ],
    });
    expect(
      (await requests[0].clone().json()).configuration.starterTasks[0],
    ).toEqual({
      assignee: { kind: 'person', user_id: 'user-id' },
      agent: 'bot|01a1793c-85f8-7961-885a-1718b0f0a9e1',
      taskTemplateId: 'task-template-id',
      configuration: {
        title: 'First',
        propertyIds: [],
        defaults: [],
        descriptionMarkdown: '',
        dates: { due: null },
      },
    });
    expect((await requests[0].json()).id).toBe('retry-id');
    expect((await template.starterTasks())[0]?.agent?.id).toBe(
      '01a1793c-85f8-7961-885a-1718b0f0a9e1',
    );
    expect((await macro.projectTemplates.list())[0].id).toBe(template.id);
    await template.update({ name: 'Replanning' });
    expect((await requests[2].clone().json()).revision).toBe(1);
    expect((await requests[2].clone().json()).configuration.dates).toEqual(
      record.configuration.dates,
    );
    await template.update({ dates: { start: null, due: null } });
    expect((await requests[4].clone().json()).revision).toBe(2);
    expect((await requests[4].clone().json()).configuration.dates).toEqual({
      start: null,
      due: null,
    });
  });

  test('capture and apply return partial progress as handles with explicit retry identity', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (request.method === 'GET')
        return Response.json({
          id: 'template-id',
          revision: 1,
          name: 'Test',
          configuration: { propertyIds: [], descriptionMarkdown: '' },
        });
      if (new URL(request.url).pathname.endsWith('/capture/project-id'))
        return Response.json({
          title: 'Captured',
          propertyIds: [],
          descriptionMarkdown: '',
          starterTasks: [],
        });
      return Response.json({
        state: 'partial_failure',
        templateRevision: 1,
        projectId: 'created-project',
        projectCreated: true,
        createdTaskIds: ['created-task'],
        completedTasks: 1,
        totalTasks: 2,
        skippedAgents: [
          { agent: 'bot|01a1793c-85f8-7961-885a-1718b0f0a9e1' },
          {
            agent: 'bot|01a1793c-85f8-7961-885a-1718b0f0a9e2',
            taskId: 'created-task',
          },
        ],
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const captured = await macro.projectTemplates.capture(
      macro.initiatives.byId('project-id'),
      { timeZone: 'UTC' },
    );
    expect(captured.title).toBe('Captured');
    const result = await macro.projectTemplates.byId('template-id').apply({
      creationId: 'retry-id',
      timeZone: 'UTC',
      project: { name: 'Created', members: [macro.users.byId('member-id')] },
    });
    expect(result.project.id).toBe('created-project');
    expect(result.createdTasks.map((task) => task.id)).toEqual([
      'created-task',
    ]);
    expect(result.state).toBe('partial_failure');
    expect(result.templateRevision).toBe(1);
    expect(
      result.skippedAgents.map(({ agent, task }) => [agent.id, task?.id]),
    ).toEqual([
      ['01a1793c-85f8-7961-885a-1718b0f0a9e1', undefined],
      ['01a1793c-85f8-7961-885a-1718b0f0a9e2', 'created-task'],
    ]);
    expect(await requests[2].clone().json()).toEqual({
      templateId: 'template-id',
      creationId: 'retry-id',
      timeZone: 'UTC',
      revision: 1,
      project: { name: 'Created', memberIds: ['member-id'] },
    });
  });

  test('resumes a partial application on a fresh handle after template deletion', async () => {
    let deleted = false;
    const requests = serve((request) => {
      const path = new URL(request.url).pathname;
      if (request.method === 'GET') {
        return deleted
          ? Response.json({ error: 'not_found' }, { status: 404 })
          : Response.json({
              id: 'template-id',
              name: 'Planning',
              revision: 7,
              configuration: { descriptionMarkdown: '', propertyIds: [] },
            });
      }
      if (path === '/project_templates/apply') {
        deleted = true;
        const attempt = requests.filter(
          (entry) => entry.method === 'POST',
        ).length;
        return Response.json({
          state: attempt === 1 ? 'partial_failure' : 'complete',
          templateRevision: 7,
          projectId: 'created-project',
          projectCreated: true,
          createdTaskIds: ['created-task'],
          completedTasks: attempt,
          totalTasks: 2,
          skippedAgents: [],
        });
      }
      return new Response(null, { status: 404 });
    });
    const client = macro();
    const input = {
      creationId: 'retry-id',
      timeZone: 'UTC',
      project: { name: 'Created', members: [client.users.byId('member-id')] },
    };

    const first = await client.projectTemplates
      .byId('template-id')
      .apply(input);
    expect(first.state).toBe('partial_failure');
    expect(first.templateRevision).toBe(7);

    const resumed = await client.projectTemplates.byId('template-id').apply({
      ...input,
      revision: first.templateRevision,
    });
    expect(resumed.state).toBe('complete');
    expect(resumed.templateRevision).toBe(7);
    expect(resumed.project.id).toBe(first.project.id);
    expect(resumed.createdTasks.map((task) => task.id)).toEqual([
      'created-task',
    ]);
    expect(
      requests.map((request) => [
        request.method,
        new URL(request.url).pathname,
      ]),
    ).toEqual([
      ['GET', '/project_templates/template-id'],
      ['POST', '/project_templates/apply'],
      ['POST', '/project_templates/apply'],
    ]);
    expect(await requests[2].json()).toEqual(await requests[1].json());
  });
});

describe('Project template deletion and captured references', () => {
  test('captures handle references and deletes only at the observed revision', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (request.method === 'DELETE')
        return new Response(null, { status: 204 });
      if (new URL(request.url).pathname.includes('capture'))
        return Response.json({
          descriptionMarkdown: '',
          propertyIds: ['field-id'],
          defaults: [],
          dates: { due: null },
          starterTasks: [
            {
              assignee: { kind: 'person', user_id: 'user-id' },
              taskTemplateId: 'task-template-id',
              configuration: {
                descriptionMarkdown: '',
                propertyIds: [],
                dates: { start: null },
              },
            },
          ],
        });
      return Response.json({
        id: 'template-id',
        name: 'Test',
        revision: 7,
        canManage: true,
        configuration: { descriptionMarkdown: '', propertyIds: [] },
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const captured = await macro.projectTemplates.capture(
      macro.initiatives.byId('project-id'),
      { timeZone: 'UTC' },
    );
    expect(captured.properties[0].property.id).toBe('field-id');
    expect(captured.dates).toEqual({ due: null });
    expect(captured.starterTasks[0].taskTemplate?.id).toBe('task-template-id');
    expect(captured.starterTasks[0].configuration.dates).toEqual({
      start: null,
    });
    expect(captured.starterTasks[0].configuration.properties).toEqual([]);
    expect(captured.starterTasks[0].assignee).toMatchObject({
      kind: 'person',
      user: { id: 'user-id' },
    });
    const template = macro.projectTemplates.byId('template-id');
    await template.delete();
    expect(new URL(requests[2].url).searchParams.get('revision')).toBe('7');
  });
});

describe('Project template revision conflicts', () => {
  test('does not retry an update at a different revision after a conflict', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input, init) => {
      const request =
        input instanceof Request ? input : new Request(input, init);
      requests.push(request.clone());
      if (request.method === 'PUT')
        return Response.json({ error: 'revision_conflict' }, { status: 409 });
      return Response.json({
        id: 'template-id',
        name: 'Draft',
        revision: 4,
        configuration: { descriptionMarkdown: '', propertyIds: [] },
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    await expect(
      macro.projectTemplates.byId('template-id').update({ name: 'New' }),
    ).rejects.toThrow();
    expect(requests).toHaveLength(2);
    expect((await requests[1].json()).revision).toBe(4);
  });
});
