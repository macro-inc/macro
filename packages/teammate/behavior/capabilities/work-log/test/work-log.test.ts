import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import type { WorkLogPorts } from '../context.ts';
import { logSeen, logWork } from '../index.ts';

const ports = (answer: () => Response | Promise<Response>) => {
  const sent: Request[] = [];
  const logged: { stream: string; entry: object }[] = [];
  const workLog: WorkLogPorts = {
    relay: async () => ({ url: 'http://relay', token: 'capability' }),
    fetch: async (request) => {
      sent.push(request);
      return answer();
    },
    trace: passthrough,
    timeoutMs: 50,
    log: {
      event: async (stream, entry) => {
        logged.push({ stream, entry });
      },
    },
    wakeId: () => '0190e3b0-0000-7000-8000-000000000001',
    id: () => '0190e3b0-0000-7000-8000-0000000000aa',
  };
  return { sent, logged, workLog };
};

/**
 * A note as `WorkLogBody` in services/agent_harness_service/src/teammates.rs
 * reads it (camelCase; `kind` one of `RuntimeKind`; `entities` `EntityLink`s).
 */
const rustNote = {
  id: '0190e3b0-0000-7000-8000-0000000000aa',
  kind: 'note',
  summary: 'Drafted the brief.',
  taskId: 'task-1',
  entities: [{ entityType: 'document', entityId: 'doc-1' }],
};

test('a note goes to the harness in its wake, in the route’s shape', async () => {
  const { sent, workLog } = ports(() => Response.json({ written: true }));
  expect(
    await logWork(
      { workLog },
      {
        summary: '  Drafted the brief.  ',
        taskId: 'task-1',
        entities: [{ entityType: 'document', entityId: 'doc-1' }],
      }
    )
  ).toEqual({ outcome: 'written' });
  const [request] = sent;
  expect(request?.url).toBe('http://relay/brain/teammate/work-log');
  expect(request?.headers.get('x-macro-agent-session-id')).toBe(
    '0190e3b0-0000-7000-8000-000000000001'
  );
  expect(await request?.json()).toEqual(rustNote);
});

// The route answers `{ "written": bool }`: false for an id it already had.
test('a row the harness already had is replayed', async () => {
  const { workLog } = ports(() => Response.json({ written: false }));
  expect(await logWork({ workLog }, { summary: 'Did it' })).toEqual({
    outcome: 'replayed',
  });
});

test('an empty note, or a link with no id, is refused before it is sent', async () => {
  const { sent, workLog } = ports(() => Response.json({ written: true }));
  await expect(logWork({ workLog }, { summary: '   ' })).rejects.toThrow();
  await expect(
    logWork(
      { workLog },
      {
        summary: 'Did it',
        entities: [{ entityType: 'document', entityId: '' }],
      }
    )
  ).rejects.toThrow();
  expect(sent).toHaveLength(0);
});

test('a refusal comes back as a value, and is logged', async () => {
  const { workLog, logged } = ports(() => new Response(null, { status: 403 }));
  expect(await logWork({ workLog }, { summary: 'Did it' })).toEqual({
    outcome: 'refused',
    status: 403,
  });
  expect(logged).toEqual([
    {
      stream: 'work-log',
      entry: {
        work_log_write: 'note',
        id: '0190e3b0-0000-7000-8000-0000000000aa',
        outcome: 'refused',
        status: 403,
      },
    },
  ]);
});

test('what the code saw is written as its own kind; an unreachable harness is logged', async () => {
  const { sent, workLog } = ports(() => Response.json({ written: true }));
  await logSeen(workLog, {
    kind: 'captcha',
    summary: 'Met a human check (turnstile): solved',
    detail: { challenge: 'turnstile', outcome: 'solved' },
  });
  expect(await sent[0]?.json()).toMatchObject({
    kind: 'captcha',
    detail: { challenge: 'turnstile', outcome: 'solved' },
    entities: [],
  });

  const down = ports(() => {
    throw new TypeError('refused');
  });
  expect(
    await logSeen(down.workLog, {
      kind: 'signIn',
      summary: 'Used the saved login for Slack',
      detail: { item: 'item-1' },
    })
  ).toEqual({ outcome: 'unreachable', error: 'TypeError: refused' });
  expect(down.logged).toHaveLength(1);
});

test('a harness that never answers is given up on in time, and logged', async () => {
  const hung = ports(() => new Promise<Response>(() => undefined));
  expect(
    await logWork({ workLog: hung.workLog }, { summary: 'Did it' })
  ).toEqual({
    outcome: 'unreachable',
    error: 'TimeoutError: the harness did not answer in time',
  });
  expect(hung.logged).toHaveLength(1);
});
