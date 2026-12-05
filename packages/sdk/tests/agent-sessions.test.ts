import { afterEach, describe, expect, test } from 'bun:test';
import type { FoldedMessage } from '../generated/agent-fold';
import type {
  AgentSessionChangesResponse,
  AgentSessionResponse,
  ExecutionRecord,
} from '../generated/agent-harness/types.gen';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;
const sessionId = '0198a4cc-e138-7670-a308-a6b766602700';
const session: AgentSessionResponse = {
  botId: '0198a4cc-e138-7670-a308-a6b766602701',
  canEdit: true,
  createdAt: '2026-08-24T12:00:00Z',
  harness: 'claude-code',
  id: sessionId,
  model: 'claude-sonnet',
  modifiedAt: '2026-08-24T12:00:00Z',
  name: 'Agent Session',
  archivedBy: null,
  archivedAt: null,
  ownerId: 'macro|owner@example.com',
  sandboxSize: 'default',
  status: { kind: 'no_messages' },
  workspace: '/workspace',
};

afterEach(() => {
  globalThis.fetch = originalFetch;
});

describe('AgentSession', () => {
  test('reads fresh changes and patch data and requests asynchronous capture', async () => {
    const requests: Request[] = [];
    const snapshot: AgentSessionChangesResponse = {
      capturing: false,
      changeset: null,
      attempt: null,
    };
    const patch = 'diff --git a/file.txt b/file.txt\n';
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      if (request.url.endsWith('/patch')) {
        return Response.json({ patch });
      }
      if (request.url.endsWith('/refresh')) {
        snapshot.capturing = true;
        return Response.json(snapshot, { status: 202 });
      }
      return Response.json(snapshot);
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });
    const agent = macro.agentSessions.byId(sessionId);

    await expect(agent.changes()).resolves.toEqual(snapshot);
    await expect(agent.changesPatch()).resolves.toBe(patch);
    await expect(agent.refreshChanges()).resolves.toMatchObject({
      capturing: true,
    });
    await expect(agent.changes()).resolves.toMatchObject({ capturing: true });

    const base = `https://agent.example.test/agent-sessions/${sessionId}/changes`;
    expect(requests.map((request) => [request.method, request.url])).toEqual([
      ['GET', base],
      ['GET', `${base}/patch`],
      ['POST', `${base}/refresh`],
      ['GET', base],
    ]);
    expect(
      requests.every(
        (request) =>
          request.headers.get('authorization') === 'Bearer user-token',
      ),
    ).toBe(true);
  });

  test('reads saved code results with both session and execution scope', async () => {
    const executionId = '0198a4cc-e138-7670-a308-a6b766602702';
    const record: ExecutionRecord = {
      executionId,
      source: 'return 42;',
      status: 'succeeded',
      result: 42,
      calls: [],
    };
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return Response.json(record);
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(
      macro.agentSessions
        .byId(sessionId)
        .codeExecutions.byId(executionId)
        .status(),
    ).resolves.toBe('succeeded');
    expect(request?.method).toBe('GET');
    expect(request?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/code-executions/${executionId}`,
    );
    expect(request?.headers.get('authorization')).toBe('Bearer user-token');
  });

  test('execution handles are lazy, cache fields, and refresh state without losing session scope', async () => {
    const requests: string[] = [];
    const executionId = '0198a4cc-e138-7670-a308-a6b766602702';
    let record: ExecutionRecord = {
      executionId,
      source: 'return null;',
      status: 'running',
      calls: [],
    };
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request.url);
      return Response.json(record);
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });
    const agent = macro.agentSessions.byId(sessionId);
    const execution = agent.codeExecutions.byId(executionId);
    expect(execution.id).toBe(executionId);
    expect(execution.session()).toBe(agent);
    expect(requests).toEqual([]);
    await expect(execution.status()).resolves.toBe('running');
    await expect(execution.source()).resolves.toBe('return null;');
    await expect(execution.calls()).resolves.toEqual([]);
    expect(requests).toHaveLength(1);
    record = { ...record, status: 'succeeded', result: null };
    await expect(execution.refresh()).resolves.toBe(execution);
    await expect(execution.status()).resolves.toBe('succeeded');
    await expect(execution.result()).resolves.toBeNull();
    expect(requests).toEqual(
      Array(2).fill(
        `https://agent.example.test/agent-sessions/${sessionId}/code-executions/${executionId}`,
      ),
    );
  });

  test('an execution reports its session work status, and the session reads the latest', async () => {
    const requests: Request[] = [];
    const report = { status: 'needs_you', at: '2026-12-04T12:00:00Z' } as const;
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      if (request.method === 'POST') return Response.json(report);
      return Response.json({ ...session, workStatus: report });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'execution-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });
    const agent = macro.agentSessions.byId(sessionId);
    const execution = agent.codeExecutions.byId(
      '0198a4cc-e138-7670-a308-a6b766602702',
    );

    await expect(execution.setWorkStatus('needs_you')).resolves.toEqual(report);
    await expect(agent.workStatus()).resolves.toEqual(report);

    expect(requests[0]?.method).toBe('POST');
    expect(requests[0]?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/work-status`,
    );
    await expect(requests[0]?.json()).resolves.toEqual({ status: 'needs_you' });
    expect(requests[1]?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}`,
    );
  });

  test('a session with no reported work status reads undefined', async () => {
    globalThis.fetch = (async (_input) => Response.json(session)) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(
      macro.agentSessions.byId(sessionId).workStatus(),
    ).resolves.toBeUndefined();
  });

  test('preserves access errors from session result endpoints', async () => {
    globalThis.fetch = (async (_input) =>
      Response.json({ message: 'Forbidden' }, { status: 403 })) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });
    const agent = macro.agentSessions.byId(sessionId);

    for (const read of [
      () => agent.changes(),
      () => agent.changesPatch(),
      () => agent.refreshChanges(),
      () =>
        agent.codeExecutions
          .byId('0198a4cc-e138-7670-a308-a6b766602702')
          .status(),
    ]) {
      await expect(read()).rejects.toMatchObject({
        name: 'MacroForbiddenError',
        status: 403,
        data: { message: 'Forbidden' },
      });
    }
  });

  test('renames through the agent-harness service with user auth', async () => {
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return new Response(null, { status: 204 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await macro.agentSessions.byId(sessionId).rename('Fix Flaky Tests');

    expect(request?.method).toBe('PUT');
    expect(request?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/name`,
    );
    expect(request?.headers.get('authorization')).toBe('Bearer user-token');
    await expect(request?.json()).resolves.toEqual({ name: 'Fix Flaky Tests' });
  });

  test('reads and replaces the caller notification settings for a session', async () => {
    const requests: Request[] = [];
    const otherSession = '0198a4cc-e138-7670-a308-a6b766602799';
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      if (request.method === 'PUT') {
        const body = (await request.clone().json()) as { enabled: string[] };
        return Response.json({ sessionId, enabled: body.enabled });
      }
      return Response.json({
        sessions: [{ sessionId: otherSession, enabled: [] }],
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { notification: 'https://notification.example.test' },
    });
    const agent = macro.agentSessions.byId(sessionId);

    // A session without settings notifies for every kind.
    await expect(agent.notificationSettings()).resolves.toEqual({
      enabled: [
        'agent_session_settled',
        'agent_session_waiting_for_input',
        'ping',
      ],
    });
    await expect(
      agent.setNotificationSettings({
        enabled: ['agent_session_waiting_for_input', 'ping'],
      }),
    ).resolves.toEqual({
      enabled: ['agent_session_waiting_for_input', 'ping'],
    });

    expect(requests.map((request) => [request.method, request.url])).toEqual([
      [
        'GET',
        'https://notification.example.test/notification_settings/agent_sessions',
      ],
      [
        'PUT',
        `https://notification.example.test/notification_settings/agent_sessions/${sessionId}`,
      ],
    ]);
    await expect(requests[1]?.json()).resolves.toEqual({
      enabled: ['agent_session_waiting_for_input', 'ping'],
    });
  });

  test('archives and unarchives a session through the agent-harness service', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      requests.push(input instanceof Request ? input : new Request(input));
      return new Response(null, { status: 204 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });
    const agentSession = macro.agentSessions.byId(sessionId);

    await agentSession.archive();
    await agentSession.unarchive();

    expect(requests.map((request) => request.method)).toEqual(['PUT', 'PUT']);
    expect(requests.map((request) => request.url)).toEqual([
      `https://agent.example.test/agent-sessions/${sessionId}/archived`,
      `https://agent.example.test/agent-sessions/${sessionId}/archived`,
    ]);
    await expect(requests[0]?.json()).resolves.toEqual({ archived: true });
    await expect(requests[1]?.json()).resolves.toEqual({ archived: false });
  });

  test('resizes a session sandbox through the agent-harness service', async () => {
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return Response.json({ size: 'large' }, { status: 200 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(
      macro.agentSessions.byId(sessionId).setSandboxSize('large'),
    ).resolves.toBe('large');

    expect(request?.method).toBe('PUT');
    expect(request?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/sandbox-size`,
    );
    await expect(request?.json()).resolves.toEqual({ size: 'large' });
  });

  test('reads and writes the caller default sandbox size', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      return Response.json({ size: 'small' }, { status: 200 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(macro.agentSessions.defaultSandboxSize()).resolves.toBe(
      'small',
    );
    await expect(
      macro.agentSessions.setDefaultSandboxSize('small'),
    ).resolves.toBe('small');

    expect(requests.map((request) => request.method)).toEqual(['GET', 'PUT']);
    expect(requests.map((request) => request.url)).toEqual([
      'https://agent.example.test/agent-sandbox-size',
      'https://agent.example.test/agent-sandbox-size',
    ]);
  });

  test('reads and replaces the caller coding preferences', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request.clone());
      return Response.json(
        { createTasks: true, openPullRequests: false },
        { status: 200 },
      );
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(macro.agentSessions.codingPreferences()).resolves.toEqual({
      createTasks: true,
      openPullRequests: false,
    });
    await expect(
      macro.agentSessions.setCodingPreferences({
        createTasks: true,
        openPullRequests: false,
      }),
    ).resolves.toEqual({ createTasks: true, openPullRequests: false });

    expect(requests.map((request) => request.method)).toEqual(['GET', 'PUT']);
    expect(requests.map((request) => request.url)).toEqual([
      'https://agent.example.test/agent-coding-preferences',
      'https://agent.example.test/agent-coding-preferences',
    ]);
    await expect(requests[1]?.json()).resolves.toEqual({
      createTasks: true,
      openPullRequests: false,
    });
  });

  test('asks the agent-harness service whether a prompt needs a coding agent', async () => {
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return Response.json({ mode: 'code' }, { status: 200 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(
      macro.agentSessions.chooseMode('Fix the login bug'),
    ).resolves.toBe('code');

    expect(request?.method).toBe('POST');
    expect(request?.url).toBe('https://agent.example.test/agent-mode-choice');
    await expect(request?.json()).resolves.toEqual({
      prompt: 'Fix the login bug',
    });
  });

  test('lists one repository branches through the agent-harness service', async () => {
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return Response.json({ branches: ['main', 'develop'] }, { status: 200 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(
      macro.agentSessions.repositoryBranches(
        'https://github.com/macro-inc/macro',
      ),
    ).resolves.toEqual(['main', 'develop']);

    expect(request?.method).toBe('GET');
    expect(request?.url).toBe(
      'https://agent.example.test/agent-repositories/branches?repoUrl=https%3A%2F%2Fgithub.com%2Fmacro-inc%2Fmacro',
    );
    expect(request?.headers.get('authorization')).toBe('Bearer user-token');
  });

  test('wraps managed creation, control, logs, and deletion', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      if (
        request.method === 'POST' &&
        request.url.endsWith('/agent-sessions')
      ) {
        return Response.json({ session }, { status: 201 });
      }
      if (request.url.endsWith('/control')) {
        return Response.json(
          { actionId: '0198a4cc-e138-7670-a308-a6b766602702', status: 'sent' },
          { status: 200 },
        );
      }
      if (request.url.endsWith('/log')) {
        return Response.json(
          {
            bot: { id: session.botId, name: 'Agent', handle: 'agent' },
            entries: [],
          },
          { status: 200 },
        );
      }
      return new Response(null, { status: 200 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    const created = await macro.agentSessions.createManaged({
      agent: macro.agents.byId(session.botId),
      prompt: 'Fix it',
      instructions: 'Prefer small diffs.',
      model: 'claude-sonnet',
      repoUrl: 'https://github.com/org/project',
      repoBranch: 'main',
    });
    await expect(created.name()).resolves.toBe('Agent Session');
    await expect(created.control({ type: 'stop' })).resolves.toEqual({
      actionId: '0198a4cc-e138-7670-a308-a6b766602702',
      status: 'sent',
    });
    await expect(created.log()).resolves.toMatchObject({ entries: [] });
    await created.delete();

    expect(requests.map((request) => request.method)).toEqual([
      'POST',
      'POST',
      'GET',
      'DELETE',
    ]);
    await expect(requests[0]?.json()).resolves.toEqual({
      botId: session.botId,
      prompt: 'Fix it',
      instructions: 'Prefer small diffs.',
      model: 'claude-sonnet',
      repoUrl: 'https://github.com/org/project',
      repoBranch: 'main',
    });
  });

  test('createManaged omits botId when no persona is named', async () => {
    let body: unknown;
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      if (
        request.method === 'POST' &&
        request.url.endsWith('/agent-sessions')
      ) {
        body = await request.json();
        return Response.json({ session }, { status: 201 });
      }
      return new Response(null, { status: 200 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await macro.agentSessions.createManaged({
      prompt: 'Fix it',
      repoUrl: 'https://github.com/org/project',
    });

    expect(body).toEqual({
      prompt: 'Fix it',
      repoUrl: 'https://github.com/org/project',
    });
  });

  test('names the reason a create was refused', async () => {
    globalThis.fetch = (async (_input) =>
      new Response(
        'repoUrl needs a Cursor coding agent; choose a Cursor agent persona or omit repoUrl',
        { status: 422, headers: { 'content-type': 'text/plain' } },
      )) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(
      macro.agentSessions.createManaged({
        agent: macro.agents.byId(session.botId),
        repoUrl: 'https://github.com/macro-inc/macro',
      }),
    ).rejects.toMatchObject({
      name: 'MacroApiError',
      status: 422,
      message:
        'Macro API error 422: repoUrl needs a Cursor coding agent; choose a Cursor agent persona or omit repoUrl',
    });
  });

  test('a created session serializes with its web app link', async () => {
    globalThis.fetch = (async (_input) =>
      Response.json({ session }, { status: 201 })) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
      webAppUrl: 'https://app.example.test',
    });

    const created = await macro.agentSessions.createManaged({
      prompt: 'Fix it',
    });

    expect(created.webUrl()).toBe(
      'https://app.example.test/app/agent/0198a4cc-e138-7670-a308-a6b766602700',
    );
    expect(JSON.parse(JSON.stringify(created))).toMatchObject({
      id: '0198a4cc-e138-7670-a308-a6b766602700',
      url: 'https://app.example.test/app/agent/0198a4cc-e138-7670-a308-a6b766602700',
    });
  });

  test('prompt is sugar over control and reports queueing', async () => {
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return Response.json(
        {
          actionId: '0198a4cc-e138-7670-a308-a6b766602703',
          status: 'queued',
        },
        { status: 200 },
      );
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(
      macro.agentSessions.byId(sessionId).prompt('Fix the flaky test'),
    ).resolves.toEqual({
      actionId: '0198a4cc-e138-7670-a308-a6b766602703',
      status: 'queued',
    });

    expect(request?.method).toBe('POST');
    expect(request?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/control`,
    );
    await expect(request?.json()).resolves.toEqual({
      type: 'prompt',
      prompt: 'Fix the flaky test',
    });
  });

  test('reads the folded log', async () => {
    const bot = { id: session.botId, name: 'Agent', handle: 'agent' };
    const messages: FoldedMessage[] = [
      {
        agentSessionId: sessionId,
        key: '0:agent',
        turn: 0,
        author: { kind: 'agent' },
        requestId: null,
        parts: [{ kind: 'text', text: 'Done.' }],
        stop: null,
        pending: false,
        segments: [],
        phase: null,
        postedAt: null,
      },
    ];
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return Response.json({ bot, messages }, { status: 200 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    await expect(
      macro.agentSessions.byId(sessionId).foldedLog(),
    ).resolves.toEqual({ bot, messages });

    expect(request?.method).toBe('GET');
    expect(request?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/log/folded`,
    );
  });

  test('lists the caller updates as session handles', async () => {
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return Response.json({
        items: [
          {
            sessionId,
            sessionName: 'Fix login',
            harness: 'cursor',
            pullRequestUrl: null,
            kind: 'tool_approval',
            summary: 'Approve send_email on Gmail',
            since: '2026-11-01T10:00:00Z',
            options: [],
          },
        ],
        truncated: false,
        truncationNotice: null,
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    const updates = await macro.agentSessions.updates();

    expect(request?.method).toBe('GET');
    expect(request?.url).toBe(
      'https://agent.example.test/agent-sessions/updates',
    );
    expect(updates.truncated).toBe(false);
    expect(updates.truncationNotice).toBeUndefined();
    expect(updates.items).toHaveLength(1);
    expect(updates.items[0]?.session.id).toBe(sessionId);
    expect(updates.items[0]).toMatchObject({
      sessionName: 'Fix login',
      harness: 'cursor',
      pullRequestUrl: undefined,
      kind: 'tool_approval',
      summary: 'Approve send_email on Gmail',
      since: '2026-11-01T10:00:00Z',
      options: [],
    });
  });

  test('lists only the held tool calls still pending as answerable approvals', async () => {
    const bot = { id: session.botId, name: 'Agent', handle: 'agent' };
    const messages: FoldedMessage[] = [
      {
        agentSessionId: sessionId,
        key: '0:agent',
        turn: 0,
        author: { kind: 'agent' },
        requestId: null,
        parts: [
          { kind: 'text', text: 'Sending it now.' },
          {
            kind: 'tool_approval',
            approvalId: 'approval-answered',
            serverSlug: 'macro',
            serverName: 'Macro',
            toolName: 'send_email',
            arguments: { to: 'a' },
            requestedBy: 'macro|teammate@example.com',
            status: 'approved',
            resolvedBy: 'macro|owner@example.com',
            remembered: false,
          },
          {
            kind: 'tool_approval',
            approvalId: 'approval-pending',
            serverSlug: 'gmail',
            serverName: 'Gmail',
            toolName: 'send_email',
            arguments: { to: 'b' },
            requestedBy: 'macro|teammate@example.com',
            status: 'pending',
            resolvedBy: null,
            remembered: false,
          },
        ],
        stop: null,
        pending: false,
        segments: [],
        phase: null,
        postedAt: null,
      },
    ];
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      if (request.url.endsWith('/log/folded')) {
        return Response.json({ bot, messages });
      }
      return Response.json({ status: 'approved' });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    const pending = await macro.agentSessions
      .byId(sessionId)
      .pendingApprovals();

    expect(pending).toHaveLength(1);
    expect(pending[0]?.approval.toJSON()).toEqual({
      id: 'approval-pending',
      sessionId,
    });
    expect(pending[0]?.requestedBy?.id).toBe('macro|teammate@example.com');
    expect(pending[0]).toMatchObject({
      serverName: 'Gmail',
      toolName: 'send_email',
      arguments: { to: 'b' },
    });

    await pending[0]?.approval.answer('approve');
    expect(requests.map((request) => [request.method, request.url])).toEqual([
      [
        'GET',
        `https://agent.example.test/agent-sessions/${sessionId}/log/folded`,
      ],
      [
        'POST',
        `https://agent.example.test/agent-sessions/${sessionId}/tool-approvals/approval-pending`,
      ],
    ]);
  });

  test('links a session to a task and returns the task handle', async () => {
    const taskId = '0198a4cc-e138-7670-a308-a6b7666027aa';
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return Response.json({
        taskId,
        reference: 'MACRO-abc',
        pullRequestUrl: 'https://github.com/acme/web/pull/7',
      });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    const linked = await macro.agentSessions
      .byId(sessionId)
      .linkTask(macro.tasks.byId(taskId));

    expect(request?.method).toBe('PUT');
    expect(request?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/task`,
    );
    expect(await request?.json()).toEqual({ taskId });
    expect(linked.task.id).toBe(taskId);
    expect(linked.reference).toBe('MACRO-abc');
    expect(linked.pullRequestUrl).toBe('https://github.com/acme/web/pull/7');
  });

  test('lists the queue and edits, steers, or removes an entry through its handle', async () => {
    const actionId = '0198a4cc-e138-7670-a308-a6b766602704';
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      if (request.method === 'GET') {
        return Response.json(
          {
            entries: [
              {
                actionId,
                kind: 'prompt',
                prompt: 'Also update the docs',
                actorUserId: 'macro|teammate@example.com',
                createdAt: '2026-08-24T12:01:00Z',
              },
            ],
          },
          { status: 200 },
        );
      }
      return new Response(null, { status: 204 });
    }) as typeof fetch;
    const macro = new Macro({
      token: 'user-token',
      hosts: { 'agent-harness': 'https://agent.example.test' },
    });

    const [queued] = await macro.agentSessions.byId(sessionId).queue();
    expect(queued?.actionId).toBe(actionId);
    expect(queued?.kind).toBe('prompt');
    expect(queued?.prompt).toBe('Also update the docs');
    expect(queued?.actorUserId).toBe('macro|teammate@example.com');
    expect(queued?.createdAt).toBe('2026-08-24T12:01:00Z');

    await queued?.edit('Also update the README');
    await queued?.steer();
    await queued?.remove();

    expect(requests.map((request) => request.method)).toEqual([
      'GET',
      'PUT',
      'POST',
      'DELETE',
    ]);
    expect(requests[1]?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/queue/${actionId}`,
    );
    await expect(requests[1]?.json()).resolves.toEqual({
      prompt: 'Also update the README',
    });
    expect(requests[2]?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/queue/${actionId}/steer`,
    );
    expect(requests[2]?.headers.get('authorization')).toBe('Bearer user-token');
    expect(requests[3]?.url).toBe(
      `https://agent.example.test/agent-sessions/${sessionId}/queue/${actionId}`,
    );
  });
});

test('session activity keeps invocation filters and lazily advances its cursor', async () => {
  const requests: URL[] = [];
  const invocationId = '0198a4cc-e138-7670-a308-a6b766602709';
  const timestamp = '2026-11-05T12:00:00Z';
  globalThis.fetch = (async (input) => {
    const request = input instanceof Request ? input : new Request(input);
    requests.push(new URL(request.url));
    return Response.json({
      activities: [
        {
          id: `row-${requests.length}`,
          agent_correlation_id: invocationId,
          actor_id: 'bot|0198a4cc-e138-7670-a308-a6b766602701',
          subject_id: 'macro|owner@example.com',
          entity_type: 'document',
          entity_id: 'document-fixture',
          action: 'edited',
          action_payload: null,
          occurred_at: timestamp,
        },
      ],
      nextCursor:
        requests.length === 1 ? { occurredAt: timestamp, id: 'row-1' } : null,
    });
  }) as typeof fetch;
  const macro = new Macro({
    token: 'fixture',
    hosts: { 'agent-harness': 'https://agent.example.test' },
  });
  const session = macro.agentSessions.byId(sessionId);
  const invocation = session.invocations.byId(invocationId);
  const activity = invocation.activity({ limit: 1 });
  expect(requests).toHaveLength(0);
  const first = await activity.next();
  expect(first.value?.invocation?.id).toBe(invocationId);
  expect(requests).toHaveLength(1);
  const second = await activity.next();
  expect(second.value?.snapshot.id).toBe('row-2');
  expect((await activity.next()).done).toBe(true);
  expect(requests).toHaveLength(2);
  expect(
    requests.every(
      (url) => url.searchParams.get('agentCorrelationId') === invocationId,
    ),
  ).toBe(true);
  expect(requests[1].searchParams.get('beforeAt')).toBe(timestamp);
  expect(requests[1].searchParams.get('beforeId')).toBe('row-1');
  expect(JSON.stringify(invocation)).not.toContain('fixture');
});

test('session activity rejects another session invocation without a request', () => {
  const macro = new Macro({ token: 'fixture' });
  const session = macro.agentSessions.byId(sessionId);
  const foreign = macro.agentSessions
    .byId('other')
    .invocations.byId('invocation');
  expect(() => session.activity({ invocation: foreign })).toThrow(
    'must belong to this session',
  );
});
