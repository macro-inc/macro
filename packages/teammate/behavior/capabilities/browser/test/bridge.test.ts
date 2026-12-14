/**
 * A script's process reaches the agent's one session through the relay: every
 * step, `withPage` included, is checked against who drives the screen and
 * spanned in the agent's process, so a script can't get around either.
 */
import { expect, test } from 'bun:test';
import { passthrough, type Trace } from '../../../agent/trace.ts';
import {
  bridgeClient,
  bridgeHandler,
  fillSecretClient,
  saveClient,
} from '../bridge.ts';
import { onPage, type Seen, type Step, step } from '../browse.ts';
import { unmarked } from '../busy.ts';
import type { BrowserPorts } from '../context.ts';
import type { Driver } from '../driver.ts';
import { click } from '../index.ts';

const keyHeader = 'x-macro-user-api-key';

/** The agent's side over a recording session, and a script's side wired straight to it. */
const wired = (driving: Driver = { kind: 'agent' }) => {
  const done: Step[] = [];
  const parents: (string | undefined)[] = [];
  const session = async (action: Step): Promise<Seen> => {
    done.push(action);
    return {
      url: 'https://example.com/',
      title: 'Example',
      events: [],
      ...(action.kind === 'page'
        ? { attach: { endpoint: 'http://127.0.0.1:9223', targetId: 'TAB-1' } }
        : { snapshot: '- button "Save" [ref=e3]' }),
    };
  };
  const trace: Trace = (name, run, parent) => {
    if (name === 'browser.step') parents.push(parent);
    return run({ set: () => undefined, traceparent: () => undefined });
  };
  const handler = bridgeHandler((action, parent) =>
    step({ driver: async () => driving, session, trace }, action, parent)
  );
  const send = bridgeClient({
    relay: async () => ({ url: 'http://127.0.0.1:4100', token: 'capability' }),
    keyHeader,
    send: handler,
  });
  return { done, parents, handler, send };
};

/** A script's context over `send`; it never attaches. */
const scriptNeeds = (send: ReturnType<typeof bridgeClient>) => {
  const browser: BrowserPorts = {
    config: {
      endpoint: 'http://127.0.0.1:9223',
      screenshots: '/state/private/browser/screenshots',
      downloads: '/state/run/browser/downloads',
      snapshots: '/state/run/browser/snapshots',
      frames: '/state/run/browser/frames',
      screenGrabber: 'ffmpeg-x11grab',
      screenDriver: '/home/agent/state/screen-driver',
      solverLease: '/state/run/browser/solver-lease.json',
      network: undefined,
      busy: undefined,
    },
    step: (action) =>
      send(action, '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01'),
    attach: async () => {
      throw new Error('a step never attaches');
    },
    withTab: async () => {
      throw new Error('a step never uses withTab');
    },
    save: async () => {
      throw new Error('a step never saves');
    },
    fillSecret: async () => {
      throw new Error('a step never fills secrets');
    },
    driving: {
      driver: async () => ({ kind: 'agent' }),
      acquire: async () => true,
      release: async () => undefined,
    },
    busy: unmarked,
    exit: async () => undefined,
  };
  return {
    browser,
    trace: passthrough,
    join: (...parts: readonly string[]) => parts.join('/'),
    clock: { now: () => Temporal.Now.instant(), sleep: async () => undefined },
  };
};

/** withPage's ports over `send`, attaching to a stand-in page and recording it. */
const pagePorts = (
  send: ReturnType<typeof bridgeClient>,
  drivers: readonly Driver[] = [{ kind: 'agent' }],
  {
    late = false,
    driver,
    onClose = async () => undefined,
  }: {
    /** Whether withPage's own timer has already run out. */
    readonly late?: boolean;
    /** Who drives, in place of `drivers`. */
    readonly driver?: () => Promise<Driver>;
    readonly onClose?: () => Promise<void>;
  } = {}
) => {
  let asked = 0;
  const attached: { endpoint: string; targetId: string }[] = [];
  let closed = 0;
  return {
    ports: {
      step: (action: Step) => send(action),
      attach: async (to: {
        readonly endpoint: string;
        readonly targetId: string;
      }) => {
        attached.push(to);
        return {
          page: { tab: to.targetId },
          close: async () => {
            closed++;
            await onClose();
          },
          dialogOpened: () => false,
        };
      },
      // Who drives, each time it is asked; the last answer from then on.
      driver:
        driver ??
        (async () =>
          drivers[Math.min(asked++, drivers.length - 1)] ?? { kind: 'agent' }),
      sleep: () => Bun.sleep(1),
      deadline: () => ({
        elapsed: late ? Promise.resolve() : new Promise<void>(() => undefined),
        cancel: () => undefined,
      }),
      trace: passthrough,
      hold: unmarked.hold,
    },
    attached,
    closed: () => closed,
  };
};

test("a script's click runs on the agent's session, and its span is a child of the script's", async () => {
  const { done, parents, send } = wired();
  const stepped = await click(scriptNeeds(send), { ref: 'e3' });
  expect(done).toEqual([{ kind: 'click', target: { ref: 'e3' } }]);
  expect(stepped.snapshot).toStartWith('<untrusted_page_content>');
  expect(parents).toEqual([
    '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
  ]);
});

test('while the owner drives, withPage never connects to the browser: the refusal comes back to the script', async () => {
  const { done, send } = wired({ kind: 'owner' });
  const { ports, attached, closed } = pagePorts(send);
  let ran = false;
  await expect(
    onPage(ports, async () => {
      ran = true;
      return 'should never run';
    })
  ).rejects.toThrow('your owner is driving your screen');
  expect(ran).toBe(false);
  expect(attached).toEqual([]);
  expect(closed()).toBe(0);
  expect(done).toEqual([]);
});

test('while the CAPTCHA solver holds the browser, withPage is refused the same way', async () => {
  const { send } = wired({ kind: 'solver', solveId: 'solve-1' });
  const { ports, attached } = pagePorts(send);
  await expect(onPage(ports, async () => 1)).rejects.toThrow('CAPTCHA solver');
  expect(attached).toEqual([]);
});

test("withPage attaches to the session's current tab, wraps what it returns, and always disconnects", async () => {
  const { send } = wired();
  const { ports, attached, closed } = pagePorts(send);
  const out = await onPage(ports, async (page) => ({ rows: 3, tab: page.tab }));
  expect(attached).toEqual([
    { endpoint: 'http://127.0.0.1:9223', targetId: 'TAB-1' },
  ]);
  expect(out).toStartWith('<untrusted_page_content>');
  expect(out).toContain('{"rows":3,"tab":"TAB-1"}');
  expect(closed()).toBe(1);
  await expect(
    onPage(ports, async () => {
      throw new Error('boom');
    })
  ).rejects.toThrow('boom');
  expect(closed()).toBe(2);
});

test('the agent side answers only well-formed steps, by POST, at its one path', async () => {
  const { handler, done } = wired();
  const post = (path: string, body: unknown, method = 'POST') =>
    handler(
      new Request(`http://127.0.0.1:4100/local/browser/${path}`, {
        method,
        ...(method === 'POST' ? { body: JSON.stringify(body) } : {}),
      })
    );
  expect((await post('step', { kind: 'snapshot' })).status).toBe(200);
  expect((await post('step', { kind: 'format-disk' })).status).toBe(400);
  expect(
    (await post('step', { kind: 'click', target: { css: 'x' } })).status
  ).toBe(400);
  expect((await post('elsewhere', { kind: 'snapshot' })).status).toBe(404);
  expect((await post('step', undefined, 'GET')).status).toBe(405);
  expect(done).toEqual([{ kind: 'snapshot' }]);
});

test("a step the session fails comes back as the script's error", async () => {
  const handler = bridgeHandler(async () => {
    throw new Error('Timeout 5000ms exceeded waiting for getByRef(e9)');
  });
  const send = bridgeClient({
    relay: async () => ({ url: 'http://127.0.0.1:4100', token: 'capability' }),
    keyHeader,
    send: handler,
  });
  await expect(send({ kind: 'click', target: { ref: 'e9' } })).rejects.toThrow(
    'getByRef(e9)'
  );
});

test('when the owner takes over while withPage runs, its connection is closed under it and it fails', async () => {
  const { send } = wired();
  const { ports, closed } = pagePorts(send, [
    { kind: 'agent' },
    { kind: 'agent' },
    { kind: 'owner' },
  ]);
  let resolveRun: (value: string) => void = () => undefined;
  const running = onPage(
    ports,
    () =>
      new Promise<string>((resolve) => {
        resolveRun = resolve;
      })
  );
  await expect(running).rejects.toThrow('your owner is driving your screen');
  expect(closed()).toBeGreaterThanOrEqual(1);
  resolveRun('too late');
});

test('withPage that runs too long is stopped by its own timer, even while asking who drives never answers', async () => {
  const { send } = wired();
  const { ports, closed } = pagePorts(send, [], {
    late: true,
    driver: () => new Promise(() => undefined),
  });
  await expect(
    onPage(ports, () => new Promise(() => undefined))
  ).rejects.toThrow('withPage ran past');
  expect(closed()).toBeGreaterThanOrEqual(1);
});

test('once the owner takes over, withPage fails even if its run finishes while the connection closes', async () => {
  const { send } = wired();
  let finish: (value: string) => void = () => undefined;
  const { ports } = pagePorts(send, [{ kind: 'owner' }], {
    // The run's value arrives while the refusal closes its connection.
    onClose: async () => finish('finished during the close'),
  });
  await expect(
    onPage(
      ports,
      () =>
        new Promise<string>((resolve) => {
          finish = resolve;
        })
    )
  ).rejects.toThrow('your owner is driving your screen');
});

test('saveToVault stores what the agent process read, and the script gets only the item', async () => {
  const token = `${'xoxb-'}1234567890-abcdefghijklmnopqrstuvwx`;
  const stored: { value: string; field: string }[] = [];
  const handler = bridgeHandler(
    async () => {
      throw new Error('no steps here');
    },
    // The agent's side: reads the field by ref, and stores it.
    async (input) => {
      stored.push({ value: token, field: input.field });
      return {
        item: {
          teamId: 't',
          itemId: 'i',
          name: 'Slack bot token',
          kind: 'api',
          version: 1,
          credentialUse: { hosts: ['slack.com'], scheme: 'bearer' },
        },
        version: 1,
      };
    }
  );
  const save = saveClient({
    relay: async () => ({ url: 'http://127.0.0.1:4100', token: 'capability' }),
    keyHeader,
    send: handler,
  });

  const saved = await save({
    ref: 'e214',
    item: {
      name: 'Slack bot token',
      kind: 'api',
      use: { hosts: ['slack.com'], scheme: 'bearer' },
    },
    field: 'secret',
  });

  expect(stored).toEqual([{ value: token, field: 'secret' }]);
  expect(saved.item.itemId).toBe('i');
  expect(JSON.stringify(saved)).not.toContain(token);
});

test('fillSecret injects through the agent process over /local/browser/fill-secret, and returns only the page snapshot', async () => {
  const filled: { target: unknown; field: string; parent?: string }[] = [];
  const handler = bridgeHandler(
    async () => {
      throw new Error('no steps here');
    },
    undefined,
    async (input, parent) => {
      filled.push({
        target: input.target,
        field: 'code' in input ? 'totp' : input.field,
        parent,
      });
      return {
        url: 'https://example.com/login',
        title: 'Login',
        snapshot: '- textbox "Password" [ref=e2]',
      };
    }
  );
  const fillSecret = fillSecretClient({
    relay: async () => ({ url: 'http://127.0.0.1:4100', token: 'capability' }),
    keyHeader,
    send: handler,
  });

  const item = {
    teamId: 't',
    itemId: 'i',
    name: 'Example login',
    kind: 'login' as const,
    version: 2,
  };
  const stepped = await fillSecret(
    { target: { ref: 'e2' }, item, field: 'password' },
    '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01'
  );
  expect(stepped.url).toBe('https://example.com/login');

  await fillSecret({ target: { label: '2FA code' }, item, code: true });
  expect(filled).toEqual([
    {
      target: { ref: 'e2' },
      field: 'password',
      parent: '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
    },
    { target: { label: '2FA code' }, field: 'totp', parent: undefined },
  ]);

  const bad = await handler(
    new Request('http://127.0.0.1:4100/local/browser/fill-secret', {
      method: 'POST',
      body: JSON.stringify({ target: { ref: 'e2' } }),
    })
  );
  expect(bad.status).toBe(400);
});
