import { expect, test } from 'bun:test';
import type { Trace } from '../../../agent/claude.ts';
import { memoryDisk } from '../../../context/test/fakes.ts';
import { pulledEvents } from '../../../events/sources/computer.ts';
import { deliverNotes } from '../../steer/deliver.ts';
import { notes } from '../../steer/notes.ts';
import { runningWakes } from '../../steer/running.ts';
import { type ComputerEvent, renderEvent } from '../events.ts';
import { harnessEvents, type PulledEvent } from '../harness.ts';
import { tellRunning } from '../notify.ts';

const join = (...parts: readonly string[]) => parts.join('/');
const clock = {
  now: () => Temporal.Instant.from('2026-12-01T10:00:00Z'),
  sleep: async () => {},
};
const handBack: ComputerEvent = {
  name: 'computer.screen.handBack',
  driverName: 'Wolf',
  startedAt: '2026-12-01T09:55:00Z',
  endedAt: '2026-12-01T09:58:00Z',
  note: 'I solved the check, carry on with the sign-up',
  reason: 'handBack',
};

test('every computer event reads as one plain note', () => {
  expect(renderEvent(handBack)).toBe(
    'Wolf handed your screen back at 2026-12-01T09:58:00Z. Anything on it may have changed while they drove: look again (read the page, take a screenshot) before you act on what you saw before.\n\nThey said:\nI solved the check, carry on with the sign-up'
  );
  expect(
    renderEvent({
      name: 'computer.screen.handBack',
      startedAt: 'a',
      endedAt: 'b',
      reason: 'idle',
    })
  ).toStartWith(
    'Your owner handed your screen back at b (they had gone idle).'
  );
  expect(
    renderEvent({
      name: 'computer.screen.takeOver',
      driverName: null,
      startedAt: 'a',
    })
  ).toStartWith('Your owner took over your screen at a.');
  expect(
    renderEvent({
      name: 'computer.solver.started',
      solveId: 's',
      at: 'a',
    })
  ).toContain('CAPTCHA solver has your browser');
  expect(
    renderEvent({
      name: 'computer.browser.dialog',
      type: 'alert',
      message: 'Hi',
    })
  ).toContain('<untrusted_page_content>');
  expect(
    renderEvent({
      name: 'computer.browser.download',
      change: 'saved',
      file: 'report.pdf',
      path: '/home/agent/Downloads/report.pdf',
    })
  ).toBe(
    'A download saved in your browser: report.pdf (/home/agent/Downloads/report.pdf)'
  );
});

test('the harness is asked through the relay: a long poll, then an acknowledgement', async () => {
  const seen: string[] = [];
  const harness = harnessEvents({
    relay: async () => ({ url: 'http://127.0.0.1:9/', token: 'cap' }),
    fetch: async (request) => {
      seen.push(
        `${request.method} ${request.url} ${request.headers.get('authorization')}${request.method === 'POST' ? ` ${await request.text()}` : ''}`
      );
      return request.method === 'GET'
        ? Response.json({
            events: [
              {
                id: '01a1fa00-0000-7000-8000-00000000c0de',
                event: { ...handBack, reason: 'someNewReason' },
              },
              {
                id: '01a1fa00-0000-7000-8000-00000000c0df',
                traceparent: 'not one',
                event: { name: 'computer.screen.somethingNew' },
              },
              { event: { name: 'computer.screen.takeOver' } },
            ],
          })
        : new Response(null, { status: 204 });
    },
  });
  const { events, unreadable } = await harness.pull(8000);
  // An event this runtime doesn't know is still returned, to be acknowledged; one with no id can't be, and is counted.
  expect(events.map(({ event }) => event.name)).toEqual([
    'computer.screen.handBack',
    'computer.screen.somethingNew',
  ]);
  expect(unreadable).toBe(1);
  expect(events[1]?.traceparent).toBeUndefined();
  await harness.ack(['01a1fa00-0000-7000-8000-00000000c0de']);
  await harness.ack([]);
  expect(seen).toEqual([
    'GET http://127.0.0.1:9/brain/computer/events?wait_ms=8000 Bearer cap',
    'POST http://127.0.0.1:9/brain/computer/events/ack Bearer cap {"ids":["01a1fa00-0000-7000-8000-00000000c0de"]}',
  ]);
  const refused = harnessEvents({
    relay: async () => ({ url: 'http://127.0.0.1:9', token: 'cap' }),
    fetch: async () => new Response('held', { status: 503 }),
  });
  await expect(refused.pull(8000)).rejects.toThrow('harness answered 503');
});

test('events are handed on one at a time, each acknowledged once handled, and a failed pull waits longer each time', async () => {
  const log: unknown[] = [];
  const acked: string[] = [];
  const slept: number[] = [];
  const spans: string[] = [];
  let pulls = 0;
  const batch: PulledEvent[] = [
    { id: '01a1fa00-0000-7000-8000-000000000001', event: handBack },
    { id: '01a1fa00-0000-7000-8000-000000000002', event: handBack },
  ];
  const trace: Trace = (name, run) => {
    spans.push(name);
    return run({ set: () => {}, traceparent: () => undefined });
  };
  const events = pulledEvents({
    computer: {
      harness: {
        pull: async () => {
          pulls += 1;
          if (pulls <= 2) throw new Error('harness away');
          return { events: pulls === 3 ? batch : [], unreadable: 0 };
        },
        ack: async (ids) => {
          acked.push(...ids);
        },
      },
    },
    clock: {
      sleep: async (ms) => {
        slept.push(ms);
      },
    },
    trace,
    log: {
      event: async (_stream, entry) => {
        log.push(entry);
      },
    },
  });
  const first = await events.next();
  expect(first.value?.id).toBe('01a1fa00-0000-7000-8000-000000000001');
  expect(acked).toEqual([]);
  const second = await events.next();
  expect(second.value?.id).toBe('01a1fa00-0000-7000-8000-000000000002');
  expect(acked).toEqual(['01a1fa00-0000-7000-8000-000000000001']);
  expect(slept).toEqual([1000, 2000]);
  expect(spans).toEqual([
    'agent.computer.poll',
    'agent.computer.poll',
    'agent.computer.poll',
  ]);
  expect(log).toHaveLength(2);
});

test('every run working now is told, but the one that caused it', async () => {
  const disk = memoryDisk();
  let next = 0;
  const left = notes({
    disk,
    join,
    directory: '/run/notes',
    orphaned: '/run/orphaned',
    clock,
    id: () => `note-${++next}`,
  });
  const running = runningWakes({ disk, join, directory: '/run/running' });
  for (const wakeId of ['wake-a', 'wake-b'])
    await running.started({
      wakeId,
      event: 'schedules',
      startedAt: '2026-12-01T09:00:00Z',
    });
  expect(
    await tellRunning(
      { running, notes: left },
      { name: 'computer.solver.started', solveId: 's', at: 'now' },
      { except: 'wake-a' }
    )
  ).toEqual({ told: 1, tasks: 0, failed: 0 });
  const deliver = deliverNotes({ notes: left, clock });
  expect(await deliver('wake-a', 'hook')).toBeUndefined();
  expect(
    (await deliver('wake-b', 'hook'))?.notes.map(({ kind }) => kind)
  ).toEqual(['computer']);
});

test('a hand-back reaches the runs working now; with a note and nobody running, it wakes the agent; a repeat is skipped', async () => {
  const { handleComputerEvent, handedBackRequest } = await import(
    '../../../events/handlers/computer.ts'
  );
  const disk = memoryDisk();
  let next = 0;
  const left = notes({
    disk,
    join,
    directory: '/run/notes',
    orphaned: '/run/orphaned',
    clock,
    id: () => `note-${++next}`,
  });
  const running = runningWakes({ disk, join, directory: '/run/running' });
  const woken: string[] = [];
  const logged: unknown[] = [];
  const context = {
    steer: {
      running,
      notes: left,
      deliver: deliverNotes({ notes: left, clock }),
      wakeId: () => undefined,
    },
    trace: ((_name, run) =>
      run({ set: () => {}, traceparent: () => undefined })) satisfies Trace,
    log: {
      event: async (_stream: string, entry: object) => {
        logged.push(entry);
      },
    },
    wake: async (request: string) => {
      woken.push(request);
      return { kind: 'done' as const, reply: '' };
    },
  };
  const handle = handleComputerEvent();
  // Nothing running: the note is an instruction, so the agent is woken with it.
  await handle(
    { id: '01a1fa00-0000-7000-8000-000000000001', event: handBack },
    context
  );
  await handle(
    { id: '01a1fa00-0000-7000-8000-000000000001', event: handBack },
    context
  );
  await Bun.sleep(0);
  expect(woken).toEqual([handedBackRequest(handBack)]);
  // A run working now is told instead.
  await running.started({
    wakeId: 'wake-a',
    event: 'schedules',
    startedAt: 'x',
  });
  await handle(
    { id: '01a1fa00-0000-7000-8000-000000000002', event: handBack },
    context
  );
  await Bun.sleep(0);
  expect(woken).toHaveLength(2);
  expect((await context.steer.deliver('wake-a', 'hook'))?.text).toContain(
    'carry on with the sign-up'
  );
  // An event this runtime can't read is only logged.
  await handle(
    {
      id: '01a1fa00-0000-7000-8000-000000000003',
      event: { name: 'computer.new' },
    },
    context
  );
  expect(logged.at(-1)).toEqual({
    id: '01a1fa00-0000-7000-8000-000000000003',
    unknown: 'computer.new',
  });
});
