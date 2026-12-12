import { describe, expect, test } from 'bun:test';
import { stayOnline } from '../index.ts';

/**
 * Waits on what the server and the presence report, never on the clock: each
 * step resolves when its event happens, so a slow machine only takes longer.
 */
describe('stayOnline', () => {
  test('connects with the API key, pings, and reconnects after a drop', async () => {
    const seen: { key: string | null; messages: string[] }[] = [];
    // The second connection has had its first ping and one from the interval.
    const pinged = Promise.withResolvers<void>();
    const server = Bun.serve<{ index: number }>({
      port: 0,
      fetch: (request, server) => {
        seen.push({
          key: request.headers.get('x-macro-user-api-key'),
          messages: [],
        });
        return server.upgrade(request, { data: { index: seen.length - 1 } })
          ? undefined
          : new Response('no', { status: 400 });
      },
      websocket: {
        message: (socket, message) => {
          const connection = seen[socket.data.index];
          connection?.messages.push(String(message));
          // Drop the first connection once it has pinged, to see it come back.
          if (socket.data.index === 0) socket.close(1012, 'restart');
          if (
            socket.data.index === 1 &&
            (connection?.messages.length ?? 0) >= 2
          )
            pinged.resolve();
        },
      },
    });
    const changes: unknown[] = [];
    const offline = Promise.withResolvers<void>();
    const online = stayOnline({
      apiKey: async () => 'k3y',
      url: `ws://127.0.0.1:${server.port}`,
      ping: 30,
      onChange: (change) => {
        changes.push(change);
        // The third change: the second connection, closed by `stop`.
        if (!change.online && changes.length > 3) offline.resolve();
      },
    });

    await pinged.promise;
    online.stop();
    await offline.promise;
    server.stop(true);

    expect(seen.length).toBe(2);
    expect(seen.every(({ key }) => key === 'k3y')).toBe(true);
    expect(seen[1]?.messages.length).toBeGreaterThan(1);
    expect(seen[1]?.messages.every((message) => message === 'ping')).toBe(true);
    expect(changes.slice(0, 3)).toEqual([
      { online: true },
      { online: false, code: 1012, reason: 'restart' },
      { online: true },
    ]);
  });

  let clock = 0;

  /**
   * A server that closes each connection as soon as it is open, or (with
   * `closeOnPing`) on its first ping; returns the waits presence asked for.
   */
  const flapping = async ({
    drops,
    closeOnPing = false,
    onPing = () => {},
  }: {
    readonly drops: number;
    readonly closeOnPing?: boolean;
    readonly onPing?: () => void;
  }) => {
    const server = Bun.serve({
      port: 0,
      fetch: (request, server) =>
        server.upgrade(request, { data: undefined })
          ? undefined
          : new Response('no', { status: 400 }),
      websocket: {
        open: (socket) => {
          if (!closeOnPing) socket.close(1008, 'refused');
        },
        message: (socket) => {
          onPing();
          socket.close(1012, 'restart');
        },
      },
    });
    const waits: number[] = [];
    const done = Promise.withResolvers<void>();
    let offline = 0;
    const online = stayOnline({
      apiKey: async () => 'k3y',
      url: `ws://127.0.0.1:${server.port}`,
      schedule: (run, after) => {
        waits.push(after);
        const timer = setTimeout(run, 0);
        return () => clearTimeout(timer);
      },
      now: () => clock,
      onChange: (change) => {
        if (!change.online && ++offline === drops) done.resolve();
      },
    });
    await done.promise;
    online.stop();
    server.stop(true);
    return waits;
  };

  test('keeps doubling the wait when each connection drops at once', async () => {
    clock = 0;
    expect(await flapping({ drops: 5 })).toEqual([
      1_000, 2_000, 4_000, 8_000, 16_000,
    ]);
  });

  test('starts the wait over after a connection that lasted a minute', async () => {
    clock = 0;
    let pings = 0;
    const waits = await flapping({
      drops: 4,
      closeOnPing: true,
      // The third connection lasts a minute; the others drop at once.
      onPing: () => {
        if (++pings === 3) clock += 60_000;
      },
    });
    expect(waits).toEqual([1_000, 2_000, 1_000, 2_000]);
  });
});
