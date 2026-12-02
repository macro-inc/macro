import { describe, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  DesktopNotReady,
  displaySocket,
  soundSocket,
  waitForBrowser,
  waitForDisplay,
  waitForSound,
  waitUntil,
} from '../desktop-ready.ts';

const quick = { every: 20 };

describe('waitForBrowser', () => {
  test('waits for a browser whose DevTools come up late', async () => {
    const probe = Bun.serve({ port: 0, fetch: () => new Response('') });
    const { port } = probe;
    probe.stop(true);
    let browser: ReturnType<typeof Bun.serve> | undefined;
    const late = setTimeout(() => {
      browser = Bun.serve({
        port,
        fetch: (request) =>
          new URL(request.url).pathname === '/json/version'
            ? Response.json({ webSocketDebuggerUrl: 'ws://x' })
            : new Response('', { status: 404 }),
      });
    }, 300);
    try {
      await waitForBrowser(`http://127.0.0.1:${port}`, {
        ...quick,
        within: 10_000,
      });
      expect(browser).toBeDefined();
    } finally {
      clearTimeout(late);
      browser?.stop(true);
    }
  });

  test('gives up on a browser that never answers', async () => {
    const probe = Bun.serve({ port: 0, fetch: () => new Response('') });
    const { port } = probe;
    probe.stop(true);
    const started = performance.now();
    const waiting = waitForBrowser(`http://127.0.0.1:${port}`, {
      ...quick,
      within: 300,
    });
    await expect(waiting).rejects.toThrow(DesktopNotReady);
    await expect(waiting).rejects.toThrow(
      `the agent's browser at http://127.0.0.1:${port} did not come up within 0.3 s`
    );
    expect(performance.now() - started).toBeGreaterThanOrEqual(300);
  });

  test("doesn't wait for a DevTools WebSocket", async () => {
    await waitForBrowser('ws://127.0.0.1:1/devtools/browser/x', {
      within: 0,
    });
  });
});

describe('waitForSound', () => {
  test('waits for a socket that comes up late, and gives up on one that never does', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'desktop-ready-'));
    const path = join(directory, 'native');
    let server: ReturnType<typeof Bun.listen> | undefined;
    const late = setTimeout(() => {
      server = Bun.listen({
        unix: path,
        socket: { data: () => undefined },
      });
    }, 300);
    try {
      await expect(
        waitForSound(`unix:${join(directory, 'never')}`, {
          ...quick,
          within: 100,
        })
      ).rejects.toThrow(
        `the agent's sound server unix:${join(directory, 'never')} did not come up within 0.1 s`
      );
      await waitForSound(`unix:${path}`, { ...quick, within: 10_000 });
      expect(server).toBeDefined();
    } finally {
      clearTimeout(late);
      server?.stop(true);
      await rm(directory, { recursive: true, force: true });
    }
  });
});

describe('waitForDisplay', () => {
  test('names the display that never came up', async () => {
    await expect(
      waitForDisplay(':4242', { ...quick, within: 100 })
    ).rejects.toThrow(
      "the agent's desktop display :4242 did not come up within 0.1 s"
    );
  });
});

describe('sockets', () => {
  test("a local display's socket, and none for a remote one", () => {
    expect(displaySocket(':1')).toBe('/tmp/.X11-unix/X1');
    expect(displaySocket(':0.0')).toBe('/tmp/.X11-unix/X0');
    expect(displaySocket('host:1')).toBeUndefined();
    expect(displaySocket(undefined)).toBeUndefined();
    expect(soundSocket('unix:/run/macro-agent/pulse/native')).toBe(
      '/run/macro-agent/pulse/native'
    );
    expect(soundSocket('tcp:localhost')).toBeUndefined();
  });
});

describe('waitUntil', () => {
  test('a check that throws counts as not ready', async () => {
    let asked = 0;
    await waitUntil(
      async () => {
        asked += 1;
        if (asked < 3) throw new Error('refused');
        return true;
      },
      'the check',
      { ...quick, within: 5_000 }
    );
    expect(asked).toBe(3);
  });
});
