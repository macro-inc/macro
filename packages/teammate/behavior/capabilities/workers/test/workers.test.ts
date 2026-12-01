// Starting, following, telling and stopping coding workers, against a fake Macro.
import { expect, test } from 'bun:test';
import { invoke } from '../../../../test/invoke.ts';
import { coderBotId, maxLive } from '../config.ts';
import {
  answerWorker,
  listWorkers,
  startWorker,
  stopWorker,
  tellWorker,
  workerStatus,
  workersModule,
} from '../index.ts';
import { pendingOf } from '../macro.ts';
import { rig, task } from './rig.ts';

const asked = {
  task: task().id,
  label: 'login redirect',
  prompt:
    'In https://github.com/acme/web, the login page redirects forever. Find why and fix it.',
};

test('a worker starts as @coder on its task: linked, named, registered, shared, watched, announced', async () => {
  const { context, sessions, comments, watch } = rig();
  const started = await startWorker(context, asked);
  expect(started.name).toBe('DB-245 login redirect');
  const session = sessions.get(started.sessionId);
  expect(session?.adopted).toEqual({
    taskId: task().id,
    name: 'DB-245 login redirect',
    owner: 'macro|owner@example.com',
  });
  expect(session?.registered).toBe(true);
  // The worker's prompt stands alone: the task, the ask, and how to report.
  expect(session?.prompt).toContain('task "Fix the login redirect" (');
  expect(session?.prompt).toContain(asked.prompt);
  expect(session?.prompt).toContain('DONE: ');
  expect(watch.on).toBe(true);
  expect(comments).toEqual([
    {
      taskId: task().id,
      text: `Started a coding worker, "DB-245 login redirect": https://macro.com/app/agent/${started.sessionId}`,
    },
  ]);
});

test("a task that isn't the agent's, is done, or already has a worker gets none", async () => {
  const { context, tasks, sessions } = rig();
  tasks.set(task().id, task({ assignees: ['macro|someone@example.com'] }));
  await expect(startWorker(context, asked)).rejects.toThrow(
    "isn't assigned to you"
  );
  tasks.set(task().id, task({ completed: true }));
  await expect(startWorker(context, asked)).rejects.toThrow('is completed');
  tasks.set(task().id, task());
  await startWorker(context, asked);
  await expect(startWorker(context, asked)).rejects.toThrow(
    'a worker is already on'
  );
  expect(sessions.size).toBe(1);
});

test('no more than the most workers run at once', async () => {
  const { context, tasks } = rig();
  for (let index = 0; index <= maxLive; index += 1) {
    const id = `0190aaaa-0000-7000-8000-00000000010${index}`;
    tasks.set(id, task({ id, slug: `DB-${300 + index}` }));
  }
  for (let index = 0; index < maxLive; index += 1)
    await startWorker(context, {
      ...asked,
      task: `0190aaaa-0000-7000-8000-00000000010${index}`,
    });
  await expect(
    startWorker(context, {
      ...asked,
      task: `0190aaaa-0000-7000-8000-00000000010${maxLive}`,
    })
  ).rejects.toThrow(`you already have ${maxLive} workers running`);
});

test('a start whose answer was lost is looked up, never repeated', async () => {
  const made = rig();
  made.failures.create = 'made';
  const started = await startWorker(made.context, asked);
  expect(made.sessions.size).toBe(1);
  expect(made.sessions.get(started.sessionId)?.registered).toBe(true);

  const lost = rig();
  lost.failures.create = 'lost';
  await expect(startWorker(lost.context, asked)).rejects.toThrow(
    "the worker didn't start"
  );
  expect(lost.sessions.size).toBe(0);

  // A refusal is an answer: no checking, no waiting.
  const refused = rig();
  refused.failures.create = 'refused';
  await expect(startWorker(refused.context, asked)).rejects.toThrow(
    "the worker didn't start"
  );
  expect(refused.clock.now().toString()).toBe('2026-12-01T20:00:00Z');

  const unknown = rig();
  unknown.failures.create = 'made';
  unknown.failures.exists = true;
  await expect(startWorker(unknown.context, asked)).rejects.toThrow(
    "isn't known whether the worker DB-245 login redirect started"
  );
  // It is recorded, so the agent can find it rather than start another.
  expect(
    (await unknown.context.workers.records.all()).map(({ name }) => name)
  ).toEqual(['DB-245 login redirect']);
});

test("a worker that can't be linked to its task is stopped, not left running untracked", async () => {
  const { context, sessions, failures } = rig();
  failures.adopt = true;
  await expect(startWorker(context, asked)).rejects.toThrow(
    "couldn't be linked to its task, so it was stopped"
  );
  expect([...sessions.values()].map(({ archivedBy }) => archivedBy)).toEqual([
    'user',
  ]);
  // It was told here, so its end is no news later.
  const [id] = sessions.keys();
  expect(await context.workers.records.stopped(id ?? '')).toBe(true);
});

test('a worker is told things, asked about, listed, and stopped with a reason on its task', async () => {
  const { context, session, comments } = rig();
  const { name, sessionId } = await startWorker(context, asked);
  expect(await workerStatus(context, { worker: name })).toEqual({
    kind: 'starting',
  });
  session(sessionId).turn = {
    kind: 'ended',
    turn: 1,
    stop: 'end_turn',
    reply: 'BLOCKED: which branch?',
  };
  await tellWorker(context, { worker: name, text: 'Use main.' });
  expect(session(sessionId).told).toEqual(['Use main.']);
  expect(
    (await listWorkers(context)).map(({ name, status }) => [name, status.kind])
  ).toEqual([[name, 'turn_done']]);
  await stopWorker(context, { worker: name, reason: 'not wanted any more' });
  expect(session(sessionId).archivedBy).toBe('user');
  expect(comments.at(-1)?.text).toBe(
    `Stopped the coding worker "${name}": not wanted any more`
  );
  await expect(
    tellWorker(context, { worker: name, text: 'Are you there?' })
  ).rejects.toThrow('has ended');
  await expect(workerStatus(context, { worker: 'nobody' })).rejects.toThrow(
    'no worker named "nobody"'
  );
});

test('input a function does not take never reaches it', async () => {
  const { context } = rig();
  expect(
    await invoke(workersModule, 'startWorker', context, {
      task: asked.task,
      label: 'x',
    })
  ).toMatchObject({ kind: 'invalid' });
  expect(
    await invoke(workersModule, 'startWorker', context, {
      ...asked,
      label: ' ',
    })
  ).toMatchObject({
    kind: 'failed',
    error: expect.stringContaining('label: empty'),
  });
});

test('what a worker asks is answered in kind', async () => {
  const { context, session } = rig();
  const { name, sessionId } = await startWorker(context, asked);
  await expect(
    answerWorker(context, { worker: name, answer: { kind: 'decline' } })
  ).rejects.toThrow("isn't waiting for an answer");
  const question = {
    kind: 'question' as const,
    requestId: 7,
    message: 'Which branch?',
    fields: ['branch'],
  };
  session(sessionId).pending = [question];
  await answerWorker(context, {
    worker: name,
    answer: { kind: 'fields', fields: { branch: 'main' } },
  });
  expect(session(sessionId).answered).toEqual([
    {
      request: question,
      answer: { kind: 'fields', fields: { branch: 'main' } },
    },
  ]);
});

test("a worker whose session can't be read doesn't hide the others", async () => {
  const { context, tasks, sessions } = rig();
  const other = task({
    id: '0190aaaa-0000-7000-8000-000000000002',
    slug: 'DB-246',
  });
  tasks.set(other.id, other);
  const first = await startWorker(context, asked);
  await startWorker(context, { ...asked, task: other.id });
  const kept = sessions.get(first.sessionId);
  sessions.delete(first.sessionId);
  expect(
    (await listWorkers(context)).map(({ name, status }) => [name, status.kind])
  ).toEqual([
    ['DB-245 login redirect', 'starting'],
    ['DB-246 login redirect', 'starting'],
  ]);
  if (kept !== undefined) sessions.set(first.sessionId, kept);
});

test("a worker that hasn't replied long after its start is stalled", async () => {
  const { context, clock } = rig();
  const { name } = await startWorker(context, asked);
  clock.advance(30 * 60 * 1000);
  expect(await workerStatus(context, { worker: name })).toEqual({
    kind: 'stalled',
    summary: 'no reply since it was started',
  });
});

test("what a worker's turn is blocked on is read off its folded log", () => {
  expect(
    pendingOf([
      {
        parts: [
          { kind: 'text', text: 'Need a branch.' },
          {
            kind: 'elicitation',
            requestId: 'q-1',
            message: 'Which branch?',
            request: {
              kind: 'form',
              schema: { properties: { branch: { type: 'string' } } },
            },
            outcome: { kind: 'pending' },
          },
          {
            kind: 'permission',
            requestId: 3,
            toolCall: 'call-1',
            options: [{ id: 'allow', name: 'Allow', kind: 'allow_once' }],
            outcome: { kind: 'selected', optionId: 'allow' },
          },
          {
            kind: 'elicitation',
            requestId: 'q-2',
            message: 'Open this link',
            request: { kind: 'url', elicitationId: 'e', url: 'https://x' },
            outcome: { kind: 'pending' },
          },
        ],
      },
    ])
  ).toEqual([
    {
      kind: 'question',
      requestId: 'q-1',
      message: 'Which branch?',
      fields: ['branch'],
    },
    {
      kind: 'question',
      requestId: 'q-2',
      message: 'Open this link',
      fields: [],
    },
  ]);
});

test("a worker runs on Macro's coding agent, or on the agent's own computer when it has one", async () => {
  const { context, sessions, computer, tasks } = rig();
  const first = await startWorker(context, asked);
  expect(sessions.get(first.sessionId)?.bot).toBe(coderBotId);
  const other = task({
    id: '0190aaaa-0000-7000-8000-000000000003',
    slug: 'DB-247',
  });
  tasks.set(other.id, other);
  await expect(
    startWorker(context, { ...asked, task: other.id, on: 'computer' })
  ).rejects.toThrow('your computer has no coding agent');
  computer.coder = { kind: 'offline' };
  await expect(
    startWorker(context, { ...asked, task: other.id, on: 'computer' })
  ).rejects.toThrow("isn't reachable now");
  const bot = '0190cccc-0000-7000-8000-000000000001';
  computer.coder = { kind: 'ready', bot };
  const second = await startWorker(context, {
    ...asked,
    task: other.id,
    on: 'computer',
  });
  expect(sessions.get(second.sessionId)?.bot).toBe(bot);
  expect(
    (await listWorkers(context)).map(({ name, on }) => [name, on])
  ).toEqual([
    ['DB-245 login redirect', 'macro'],
    ['DB-247 login redirect', 'computer'],
  ]);
});

test("your computer runs one worker at a time; Macro's runs two", async () => {
  const { context, computer, tasks } = rig();
  computer.coder = {
    kind: 'ready',
    bot: '0190cccc-0000-7000-8000-000000000001',
  };
  const ids = [
    '0190aaaa-0000-7000-8000-000000000011',
    '0190aaaa-0000-7000-8000-000000000012',
  ];
  for (const [index, id] of ids.entries())
    tasks.set(id, task({ id, slug: `DB-${400 + index}` }));
  await startWorker(context, { ...asked, task: ids[0] ?? '', on: 'computer' });
  await expect(
    startWorker(context, { ...asked, task: ids[1] ?? '', on: 'computer' })
  ).rejects.toThrow('already running on your computer');
  await startWorker(context, { ...asked, task: ids[1] ?? '' });
});

test('a server error on a start is looked up, not taken as final', async () => {
  const { context, sessions, failures } = rig();
  failures.create = 'made-5xx';
  const started = await startWorker(context, asked);
  expect(sessions.get(started.sessionId)?.registered).toBe(true);
});
