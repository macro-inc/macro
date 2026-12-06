import { describe, expect, test } from 'bun:test';
import type { EventContext } from '../../../core/agent.ts';
import { behavior, serve } from '../../../core/behavior.ts';
import { lifecycle } from '../../../core/hook.ts';
import { maintenance } from '../../../core/maintenance.ts';
import type { Files } from '../../../core/state.ts';
import {
  fileCursor,
  type Receipt,
  retryDelayMs,
  type ServerEvent,
  type ServerEventsFailure,
  serverEvents,
} from '../index.ts';

type Logged = ServerEvent & { readonly kind: string };

const occurredAt = '2026-12-06T10:00:00Z';
const logged = (seq: number, traceparent?: string): Logged => ({
  id: `e${seq}`,
  seq,
  kind: 'message.posted',
  occurredAt,
  ...(traceparent === undefined ? {} : { traceparent }),
});

const memoryFiles = (): Files & { readonly text: Map<string, string> } => {
  const text = new Map<string, string>();
  return {
    text,
    read: async (path) => text.get(path),
    write: async (path, value) => {
      text.set(path, value);
    },
  };
};

/**
 * A server's log: `list` answers the events after `after` (after the ack
 * when undefined), at most `page` at a time, and with none waits until
 * `emit` adds one. `ack` answers at once unless `holdAcks`.
 */
const logServer = (
  options: { readonly page?: number; readonly holdAcks?: boolean } = {}
) => {
  const log: Logged[] = [];
  let ackedSeq = 0;
  const reads: (number | undefined)[] = [];
  const acks: number[] = [];
  const heldAcks: (() => void)[] = [];
  let arrived = Promise.withResolvers<void>();
  return {
    reads,
    acks,
    ackedSeq: () => ackedSeq,
    emit: (...events: Logged[]) => {
      log.push(...events);
      arrived.resolve();
      arrived = Promise.withResolvers<void>();
    },
    releaseAck: () => heldAcks.shift()?.(),
    list: async (after: number | undefined): Promise<readonly Logged[]> => {
      reads.push(after);
      for (;;) {
        const from = after ?? ackedSeq;
        const found = log
          .filter(({ seq }) => seq > from)
          .slice(0, options.page ?? 100);
        if (found.length > 0) return found;
        await arrived.promise;
      }
    },
    ack: async ({ seq }: Receipt): Promise<void> => {
      acks.push(seq);
      if (options.holdAcks === true)
        await new Promise<void>((resolve) => heldAcks.push(resolve));
      ackedSeq = Math.max(ackedSeq, seq);
    },
  };
};

const cursorFile = 'run/server-events/cursor.json';

const rig = (
  server: ReturnType<typeof logServer>,
  files = memoryFiles(),
  cursor = fileCursor({ files, file: cursorFile })
) => {
  const failures: ServerEventsFailure[] = [];
  const slept: number[] = [];
  return {
    files,
    failures,
    slept,
    events: serverEvents<Logged>({
      list: server.list,
      ack: server.ack,
      cursor,
      clock: {
        sleep: async (ms) => {
          slept.push(ms);
        },
      },
      onError: (failure) => failures.push(failure),
    }),
  };
};

const storedSeq = (files: ReturnType<typeof memoryFiles>) =>
  JSON.parse(files.text.get(cursorFile) ?? 'null')?.seq;

/** Lets pending promise callbacks (a sent ack, its answer) run. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('serverEvents', () => {
  test('delivers every event in seq order, across pages, and writes each receipt once its handler is done', async () => {
    const server = logServer({ page: 2 });
    const { events, files } = rig(server);
    server.emit(logged(1), logged(2), logged(4), logged(7));
    const seen: { seq: number; stored: number | undefined }[] = [];
    for await (const event of events) {
      seen.push({ seq: event.seq, stored: storedSeq(files) });
      if (event.seq === 7) break;
    }
    // Each handler ran with the previous event's receipt on disk.
    expect(seen).toEqual([
      { seq: 1, stored: undefined },
      { seq: 2, stored: 1 },
      { seq: 4, stored: 2 },
      { seq: 7, stored: 4 },
    ]);
    expect(server.reads).toEqual([undefined, 2]);
  });

  test('a first run reads from the server ack', async () => {
    const server = logServer();
    const { events } = rig(server);
    server.emit(logged(1));
    for await (const _ of events) break;
    expect(server.reads).toEqual([undefined]);
  });

  test('acks one at a time; receipts that waited go in the next ack', async () => {
    const server = logServer({ holdAcks: true });
    const { events, files } = rig(server);
    server.emit(logged(1), logged(2), logged(3), logged(4));
    const iterator = events[Symbol.asyncIterator]();
    for (let handled = 0; handled < 4; handled += 1) await iterator.next();
    // The fourth is being handled; three receipts are written.
    await settle();
    expect(storedSeq(files)).toBe(3);
    expect(server.acks).toEqual([1]);
    server.releaseAck();
    await settle();
    expect(server.acks).toEqual([1, 3]);
    server.releaseAck();
    await settle();
    expect(server.ackedSeq()).toBe(3);
    expect(server.acks).toEqual([1, 3]);
  });

  test('after a crash, the next process resumes from the receipt and gets the event in flight again', async () => {
    const server = logServer();
    const files = memoryFiles();
    const first = rig(server, files);
    server.emit(logged(1), logged(2), logged(3));
    const handledFirst: number[] = [];
    // The first process handles 1, then crashes while handling 2.
    for await (const event of first.events) {
      handledFirst.push(event.seq);
      if (event.seq === 2) break;
    }
    expect(handledFirst).toEqual([1, 2]);
    expect(storedSeq(files)).toBe(1);

    const second = rig(server, files);
    const handledSecond: number[] = [];
    for await (const event of second.events) {
      handledSecond.push(event.seq);
      if (event.seq === 3) break;
    }
    expect(handledSecond).toEqual([2, 3]);
    expect(server.reads.at(-1)).toBe(1);
  });

  test('a receipt that cannot be read starts from the server ack, and says so', async () => {
    const server = logServer();
    const files = memoryFiles();
    files.text.set(cursorFile, 'not json');
    const { events, failures } = rig(server, files);
    server.emit(logged(1));
    for await (const _ of events) break;
    expect(server.reads).toEqual([undefined]);
    expect(failures.map(({ phase }) => phase)).toEqual(['cursor']);
  });

  test('a failed read is tried again, 1 s then doubling', async () => {
    const server = logServer();
    let failing = 3;
    const failures: ServerEventsFailure[] = [];
    const slept: number[] = [];
    const events = serverEvents<Logged>({
      list: async (after) => {
        if (failing > 0) {
          failing -= 1;
          throw new Error('503');
        }
        return server.list(after);
      },
      ack: server.ack,
      cursor: fileCursor({ files: memoryFiles(), file: cursorFile }),
      clock: {
        sleep: async (ms) => {
          slept.push(ms);
        },
      },
      onError: (failure) => failures.push(failure),
    });
    server.emit(logged(1));
    for await (const _ of events) break;
    expect(slept).toEqual([1_000, 2_000, 4_000]);
    expect(failures.map(({ phase }) => phase)).toEqual([
      'list',
      'list',
      'list',
    ]);
  });

  test('a failed receipt write holds the next event until it is written', async () => {
    const server = logServer();
    const files = memoryFiles();
    let failing = 1;
    const { events, failures, slept } = rig(server, files, {
      read: async () => undefined,
      write: async (receipt) => {
        if (failing > 0) {
          failing -= 1;
          throw new Error('disk full');
        }
        files.text.set(cursorFile, JSON.stringify(receipt));
      },
    });
    server.emit(logged(1), logged(2));
    for await (const event of events) if (event.seq === 2) break;
    expect(storedSeq(files)).toBe(1);
    expect(slept).toEqual([1_000]);
    expect(failures.map(({ phase }) => phase)).toEqual(['cursor']);
  });

  test('retries wait 1 s, doubling, at most 60 s', () => {
    expect([1, 2, 3, 6, 7, 20].map(retryDelayMs)).toEqual([
      1_000, 2_000, 4_000, 32_000, 60_000, 60_000,
    ]);
  });
});

describe('serverEvents under a runtime', () => {
  test("a wake's event carries the server event's id, trace and time", async () => {
    const server = logServer();
    const { events } = rig(server);
    const traceparent =
      '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01';
    server.emit(logged(1, traceparent), logged(2));
    const woken: EventContext[] = [];
    const both = Promise.withResolvers<void>();
    const agent = behavior()
      .source({ teammateEvents: events })
      .on(
        (sources) => sources.teammateEvents,
        async (_event, { wake }) => {
          await wake('look');
        }
      )
      .on(
        (sources) => sources.hooks.failed,
        async () => {}
      );
    void serve(agent, lifecycle(), {
      accept: async () => {},
      wakeFor: async (_request, { source: _, ...event }) => {
        woken.push(event);
        if (woken.length === 2) both.resolve();
        return { kind: 'done', reply: '' };
      },
    });
    await both.promise;
    expect(woken.map(({ payload: _, ...event }) => event)).toEqual([
      { name: 'teammateEvents', id: 'e1', occurredAt, traceparent },
      { name: 'teammateEvents', id: 'e2', occurredAt },
    ]);
  });

  test('a fence holds a pulled event; the drain waits for the receipt, and the next runtime replays the held event', async () => {
    const server = logServer();
    const files = memoryFiles();
    const writing = Promise.withResolvers<void>();
    const written = Promise.withResolvers<void>();
    const cursor = fileCursor({ files, file: cursorFile });
    const { events } = rig(server, files, {
      read: cursor.read,
      write: async (receipt) => {
        writing.resolve();
        await written.promise;
        await cursor.write(receipt);
      },
    });
    server.emit(logged(1), logged(2));
    const control = maintenance();
    const drained = Promise.withResolvers<void>();
    control.change(() => {
      if (control.drained() === 'update') drained.resolve();
    });
    const handled: number[] = [];
    const agent = behavior()
      .source({ teammateEvents: events })
      .on(
        (sources) => sources.teammateEvents,
        async (event) => {
          handled.push(event.seq);
          // The update starts while the first event is being handled.
          control.setFence('update');
        }
      )
      .on(
        (sources) => sources.hooks.failed,
        async () => {}
      );
    void serve(agent, lifecycle(), {
      control,
      accept: async () => {},
      wakeFor: async () => ({ kind: 'done', reply: '' }),
    });
    await writing.promise;
    // Handled, but its receipt isn't on disk yet: not drained.
    expect(control.drained()).toBeUndefined();
    written.resolve();
    await drained.promise;
    expect(handled).toEqual([1]);
    expect(storedSeq(files)).toBe(1);

    // The next runtime starts from the receipt: the held event comes again.
    const next = rig(server, files);
    for await (const event of next.events) {
      handled.push(event.seq);
      break;
    }
    expect(handled).toEqual([1, 2]);
  });
});
