/**
 * The real thing: the area's session on a Chromium, over a local site.
 * Runs when `chromium` is on PATH (the agent's image has it).
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { link, mkdir, mkdtemp, rm, symlink } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, type Running } from '@macro-inc/muppet/utilities/browser';
import { type Dialog, chromium as playwright } from 'playwright-core';
import { passthrough } from '../../../agent/trace.ts';
import { keyHeader, startRelay } from '../../../context/relay.ts';
import { defaultSettings } from '../../settings/registry.ts';
import { bridgeClient, bridgeHandler, routeName } from '../bridge.ts';
import { nothingPastedMark, type Step, type Stepped, step } from '../browse.ts';
import { connectTo } from '../context.ts';
import { dangerMark } from '../danger.ts';
import { browserSession } from '../session.ts';

const available = Bun.which('chromium') !== null;
const port = 9437;
const endpoint = `http://127.0.0.1:${port}`;

let profile = '';
let running: Running | undefined;
let site: ReturnType<typeof Bun.serve> | undefined;
let session: ReturnType<typeof browserSession> | undefined;
let deleted = '';

const page = (body: string) =>
  new Response(`<!doctype html><title>Test</title>${body}`, {
    headers: { 'content-type': 'text/html' },
  });

const pages: Readonly<Record<string, string>> = {
  '/form': `<form onsubmit="event.preventDefault(); document.body.innerText = 'Hi ' + user.value">
      <label>User <input id="user"></label><label>Password <input id="password" type="password"></label>
      <button>Sign in</button></form>`,
  '/combo': `<input aria-label="Account" id="q"><ul id="list" role="listbox"></ul>
      <script>q.oninput = () => setTimeout(() => { list.innerHTML = ''; for (const n of ['Acme', 'Acme Labs']) { const li = document.createElement('li'); li.setAttribute('role','option'); li.textContent = n; li.onclick = () => { q.value = n; list.innerHTML = '' }; list.append(li) } }, 200)</script>`,
  '/danger': `<button onclick="if (confirm('Delete it?')) { const n = prompt('Type its name'); fetch('/delete', { method: 'POST', body: n }).then(() => document.body.append('Deleted')) }">Delete</button>
      <a href="/receipt" target="_blank">Receipt</a>`,
  '/receipt': `<a href="/receipt.txt" download>Download receipt</a>`,
  '/token': `<label>Bot token <input readonly id="token" value="${'xoxb-'}1234567890-abcdefghijklmnopqrstuvwx"></label>`,
  '/pay': `<style>input { background: #fff; color: #000; font: 32px sans-serif; width: 400px; height: 60px }</style>
      <label>Name <input id="name" value="Ada Lovelace"></label>
      <label>Card number <input id="card" autocomplete="cc-number" value="4242 4242 4242 4242"></label>
      <label>Note <input id="note"></label>`,
  '/checkout': `<p id="out">unpaid</p>
      <form onsubmit="event.preventDefault(); out.textContent = 'paid'">
        <label>Email <input id="email"></label>
        <label>Card number <input id="card" autocomplete="cc-number"></label>
        <button type="button" onclick="out.textContent = 'coupon applied'">Apply coupon</button>
        <label><input type="checkbox" id="terms"> I agree to the Terms of Service</label>
        <button>Continue</button>
      </form>
      <button onclick="out.textContent = 'account deleted'">Delete my account</button>`,
  '/upload': `<input type="file" id="f" style="display:none" onchange="out.textContent = this.files[0].name"><button onclick="f.click()">Choose file</button><p id="out"></p>`,
};

beforeAll(async () => {
  if (!available) return;
  profile = await mkdtemp(join(tmpdir(), 'agent-browser-'));
  running = await chromium({ profile, port });
  site = Bun.serve({
    port: 0,
    hostname: '127.0.0.1',
    fetch: async (request) => {
      const { pathname } = new URL(request.url);
      if (pathname === '/delete') {
        deleted = await request.text();
        return new Response('ok');
      }
      if (pathname === '/receipt.txt')
        return new Response('code: RC-42', {
          headers: {
            'content-disposition': 'attachment; filename="receipt.txt"',
          },
        });
      const body = pages[pathname];
      return body === undefined
        ? new Response('no', { status: 404 })
        : page(body);
    },
  });
  session = browserSession({
    endpoint,
    downloads: join(profile, 'downloads'),
    snapshots: join(profile, 'snapshots'),
    join,
    captureScreen: () => Promise.reject(new Error('no screen in this test')),
    keyDelayMs: () => Promise.resolve(defaultSettings.typingKeyDelayMs),
  });
});

afterAll(async () => {
  await session?.close();
  site?.stop(true);
  await running?.stop();
  if (profile !== '') await rm(profile, { recursive: true, force: true });
});

const at = (path: string) => `http://127.0.0.1:${site?.port}${path}`;

const run = (action: Step): Promise<Stepped> => {
  if (session === undefined) throw new Error('no session');
  return step(
    {
      driver: async () => ({ kind: 'agent' }),
      session: session.step,
      trace: passthrough,
    },
    action
  );
};

/** The ref of the first snapshot line matching `line`. */
const ref = (stepped: Stepped, line: RegExp): string => {
  const found = (stepped.snapshot ?? '')
    .split('\n')
    .find((each) => line.test(each))
    ?.match(/\[ref=(\w+)\]/)?.[1];
  if (found === undefined) throw new Error(`no ${line} in ${stepped.snapshot}`);
  return found;
};

test.skipIf(!available)(
  'a login by refs from one snapshot, each step returning the page as it is now',
  async () => {
    const opened = await run({ kind: 'open', url: at('/form') });
    expect(opened.snapshot).toContain('textbox "User"');
    await run({
      kind: 'fill',
      target: { ref: ref(opened, /textbox "User"/) },
      text: 'ada',
    });
    // The refs of the first snapshot still hold in a later step.
    const after = await run({
      kind: 'click',
      target: { ref: ref(opened, /button "Sign in"/) },
    });
    expect(after.snapshot).toContain('Hi ada');
  }
);

test.skipIf(!available)(
  'a list that appears after typing, picked by role and name, and a stale ref that fails fast with the page as it is',
  async () => {
    await run({ kind: 'open', url: at('/combo') });
    const typed = await run({
      kind: 'type',
      target: { label: 'Account' },
      text: 'Ac',
    });
    const listed = typed.snapshot?.includes('option')
      ? typed
      : await run({ kind: 'wait', text: 'Acme Labs' });
    const stale = ref(listed, /option "Acme Labs"/);
    await run({
      kind: 'click',
      target: { role: 'option', name: 'Acme Labs', exact: true },
    });
    const started = Date.now();
    await expect(
      run({ kind: 'click', target: { ref: stale } })
    ).rejects.toThrow('use the refs of the page as it is now');
    expect(Date.now() - started).toBeLessThan(15_000);
  }
);

test.skipIf(!available)(
  'a confirm, then a prompt, then a new tab and a download: each reported, nothing hangs',
  async () => {
    const opened = await run({ kind: 'open', url: at('/danger') });
    const asked = await run({
      kind: 'click',
      target: { ref: ref(opened, /button "Delete"/) },
    });
    expect(asked.dialog?.type).toBe('confirm');
    await expect(run({ kind: 'snapshot' })).resolves.toHaveProperty('dialog');
    await expect(
      run({ kind: 'click', target: { text: 'Receipt' } })
    ).rejects.toThrow('a dialog is open');
    const prompted = await run({ kind: 'dialog', accept: true });
    expect(prompted.dialog?.type).toBe('prompt');
    const done = await run({ kind: 'dialog', accept: true, text: 'bakeoff' });
    expect(done.dialog).toBeUndefined();
    expect(deleted).toBe('bakeoff');

    const tab = await run({
      kind: 'click',
      target: { role: 'link', name: 'Receipt' },
    });
    expect(tab.events).toContain('a new tab opened and is now current');
    expect(tab.url).toEndWith('/receipt');
    const got = await run({
      kind: 'click',
      target: { text: 'Download receipt' },
    });
    // The download finishes a moment after the click, later on a busy machine.
    let events = got.events ?? '';
    for (
      let waits = 0;
      !events.includes('download saved') && waits < 20;
      waits++
    )
      events += (await run({ kind: 'wait', ms: 500 })).events ?? '';
    const prefix = 'download saved: ';
    const saved = events
      .split('\n')
      .find((line) => line.startsWith(prefix))
      ?.slice(prefix.length);
    expect(saved).toBeDefined();
    expect(await Bun.file(saved ?? '').text()).toBe('code: RC-42');
    const listed = await run({ kind: 'tabs' });
    expect(
      listed.tabs?.filter(({ current }) => current).map(({ url }) => url)
    ).toEqual([at('/receipt')]);
  }
);

test.skipIf(!available)(
  'uploads through a button that opens the file chooser',
  async () => {
    const file = join(profile, 'avatar.png');
    await Bun.write(file, 'not really a png');
    await run({ kind: 'open', url: at('/upload') });
    const uploaded = await run({
      kind: 'upload',
      target: { role: 'button', name: 'Choose file' },
      paths: [file],
    });
    expect(uploaded.snapshot).toContain('avatar.png');
  }
);

test.skipIf(!available)(
  'pastes the clipboard into a field, so a vault secret never passes through the agent',
  async () => {
    await run({ kind: 'open', url: at('/form') });
    const browser = await playwright.connectOverCDP(endpoint);
    const context = browser.contexts()[0];
    // The session's current tab, which this second connection may list in another order.
    const tab = context?.pages().find((each) => each.url() === at('/form'));
    if (context === undefined || tab === undefined) throw new Error('no page');
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await tab.bringToFront();
    // What copySecret does on the computer with xclip, done here by the page.
    await tab.evaluate("navigator.clipboard.writeText('s3cret-value')");
    await run({ kind: 'paste', target: { label: 'Password' } });
    expect(await tab.inputValue('#password')).toBe('s3cret-value');
    // A clipboard that holds nothing (its one paste used, its time up) pastes nothing: said, not passed off as done.
    await run({ kind: 'open', url: at('/form') });
    await tab.evaluate("navigator.clipboard.writeText('')");
    await expect(
      run({ kind: 'paste', target: { label: 'Password' } })
    ).rejects.toThrow(nothingPastedMark);
    expect(await tab.inputValue('#password')).toBe('');
    await browser.close();
  }
);

test.skipIf(!available)(
  'a screenshot is a PNG at the path asked for',
  async () => {
    const shot = join(profile, 'page.png');
    const stepped = await run({ kind: 'screenshot', path: shot });
    expect(stepped.path).toBe(shot);
    expect(stepped.shot?.bytes).toBe((await Bun.file(shot).bytes()).length);
    expect([...(await Bun.file(shot).bytes()).subarray(1, 4)]).toEqual([
      0x50, 0x4e, 0x47,
    ]);
  }
);

/** Whether every pixel of a PNG is black: what a masked field looks like. */
const allBlack = async (png: Uint8Array): Promise<boolean> => {
  const { default: sharp } = await import('sharp');
  const pixels = await sharp(png).removeAlpha().raw().toBuffer();
  return pixels.every((channel) => channel < 16);
};

/** The session's tab at `path`, through a connection of the test's own. */
const tabAt = async (path: string) => {
  const browser = await playwright.connectOverCDP(endpoint);
  const context = browser.contexts()[0];
  const tab = context?.pages().find((each) => each.url() === at(path));
  if (context === undefined || tab === undefined) throw new Error('no page');
  return { browser, context, tab };
};

test.skipIf(!available)(
  'on a checkout page, paying (its button, or Enter in its card form), accepting its terms, deleting the account and handing a script the page are refused and change nothing; an ordinary button still works',
  async () => {
    await run({ kind: 'open', url: at('/checkout') });
    const outcome = async () =>
      (await run({ kind: 'read', target: { selector: '#out' } })).text;
    for (const action of [
      { kind: 'click', target: { role: 'button', name: 'Continue' } },
      { kind: 'press', key: 'Enter', target: { label: 'Card number' } },
      { kind: 'press', key: 'Enter', target: { label: 'Email' } },
      {
        kind: 'check',
        target: { label: 'I agree to the Terms of Service' },
        checked: true,
      },
      { kind: 'click', target: { role: 'button', name: 'Delete my account' } },
      { kind: 'page' },
    ] satisfies Step[])
      await expect(run(action)).rejects.toThrow(dangerMark);
    expect(await outcome()).toContain('unpaid');
    const tab = await tabAt('/checkout');
    expect(await tab.tab.locator('#terms').isChecked()).toBe(false);
    await tab.browser.close();

    await run({
      kind: 'click',
      target: { role: 'button', name: 'Apply coupon' },
    });
    expect(await outcome()).toContain('coupon applied');
  }
);

test.skipIf(!available)(
  'an approval lets one payment by: used up for its danger before the click, never for another danger or a second time',
  async () => {
    const used: string[] = [];
    const approving = browserSession({
      endpoint,
      downloads: join(profile, 'downloads'),
      snapshots: join(profile, 'snapshots'),
      join,
      captureScreen: () => Promise.reject(new Error('no screen in this test')),
      keyDelayMs: () => Promise.resolve(defaultSettings.typingKeyDelayMs),
      useApproval: async (approval, danger) => {
        const fresh = approval === 'yes-to-pay' && danger === 'payment';
        if (!fresh || used.includes(approval)) return false;
        used.push(approval);
        return true;
      },
    });
    const approved = (action: Step) =>
      step(
        {
          driver: async () => ({ kind: 'agent' }),
          session: approving.step,
          trace: passthrough,
        },
        action
      );
    await approved({ kind: 'open', url: at('/checkout') });
    const pay = {
      kind: 'click',
      target: { role: 'button', name: 'Continue' },
      approval: 'yes-to-pay',
    } satisfies Step;
    await expect(
      approved({
        kind: 'click',
        target: { role: 'button', name: 'Delete my account' },
        approval: 'yes-to-pay',
      })
    ).rejects.toThrow(dangerMark);
    await approved(pay);
    expect(
      (await approved({ kind: 'read', target: { selector: '#out' } })).text
    ).toContain('paid');
    await expect(approved(pay)).rejects.toThrow(dangerMark);
    expect(used).toEqual(['yes-to-pay']);
    await approving.close();
  }
);

test.skipIf(!available)(
  'a screenshot blacks out a card field and a field a vault value was pasted into, and nothing else',
  async () => {
    await run({ kind: 'open', url: at('/pay') });
    const { browser, context, tab } = await tabAt('/pay');
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await tab.bringToFront();
    await tab.evaluate("navigator.clipboard.writeText('s3cret-value')");
    await run({ kind: 'paste', target: { label: 'Note' } });
    await browser.close();

    const shotOf = async (label: string) => {
      const path = join(profile, `${label}.png`);
      const stepped = await run({
        kind: 'screenshot',
        path,
        element: { label },
      });
      expect(stepped.shot?.masked).toBe(2);
      return Bun.file(path).bytes();
    };
    expect(await allBlack(await shotOf('Card number'))).toBe(true);
    expect(await allBlack(await shotOf('Note'))).toBe(true);
    expect(await allBlack(await shotOf('Name'))).toBe(false);
  }
);

test.skipIf(!available)(
  "a screen capture sees the page's secret fields blacked out, and the page is as it was after",
  async () => {
    await run({ kind: 'open', url: at('/pay') });
    const { browser, tab } = await tabAt('/pay');
    const box = await tab.locator('#card').boundingBox();
    if (box === null) throw new Error('no card field');
    // The display, as the screen capture reads it: the tab as it is drawn.
    const screened = browserSession({
      endpoint,
      downloads: join(profile, 'downloads'),
      snapshots: join(profile, 'snapshots'),
      join,
      // The display shows the window in front: bring the tab there first,
      // since a tab behind another window may draw no frame to capture.
      captureScreen: async () => {
        await tab.bringToFront();
        return tab.screenshot({ clip: box });
      },
      keyDelayMs: () => Promise.resolve(defaultSettings.typingKeyDelayMs),
    });
    try {
      const path = join(profile, 'screen.png');
      const stepped = await step(
        {
          driver: async () => ({ kind: 'agent' }),
          session: screened.step,
          trace: passthrough,
        },
        { kind: 'screenshot', path, area: { kind: 'screen' } }
      );
      // Every open tab's secret fields count, not only this one's.
      expect(stepped.shot?.masked).toBeGreaterThanOrEqual(1);
      expect(await allBlack(await Bun.file(path).bytes())).toBe(true);
      expect(await allBlack(await tab.screenshot({ clip: box }))).toBe(false);
    } finally {
      // A connection left open auto-dismisses every later test's dialogs.
      await screened.close();
      await browser.close();
    }
  }
);

test.skipIf(!available)(
  'a screen capture blacks out the secret fields of every open tab, not only the current one',
  async () => {
    const screenedBrowser = await playwright.connectOverCDP(endpoint);
    const context = screenedBrowser.contexts()[0];
    if (context === undefined) throw new Error('no context');
    const other = await context.newPage();
    let box: { x: number; y: number; width: number; height: number } | null =
      null;
    const screened = browserSession({
      endpoint,
      downloads: join(profile, 'downloads'),
      snapshots: join(profile, 'snapshots'),
      join,
      // The display shows the other tab, not the session's current one.
      captureScreen: async () => {
        if (box === null) throw new Error('no card field');
        await other.bringToFront();
        return other.screenshot({ clip: box });
      },
      keyDelayMs: () => Promise.resolve(defaultSettings.typingKeyDelayMs),
    });
    const stepWith = (action: Step) =>
      step(
        {
          driver: async () => ({ kind: 'agent' }),
          session: screened.step,
          trace: passthrough,
        },
        action
      );
    try {
      await stepWith({ kind: 'open', url: at('/form') });
      await other.goto(at('/pay'));
      box = await other.locator('#card').boundingBox();
      const path = join(profile, 'screen-other-tab.png');
      const stepped = await stepWith({
        kind: 'screenshot',
        path,
        area: { kind: 'screen' },
      });
      expect(stepped.shot?.masked).toBeGreaterThanOrEqual(1);
      expect(await allBlack(await Bun.file(path).bytes())).toBe(true);
      if (box === null) throw new Error('no card field');
      expect(await allBlack(await other.screenshot({ clip: box }))).toBe(false);
    } finally {
      await other.close();
      await screened.close();
      await screenedBrowser.close();
    }
  }
);

test.skipIf(!available)(
  "two scripts, each in a process of its own, share the agent's session over the relay: the second clicks a ref the first saw",
  async () => {
    const handler = bridgeHandler((action, parent) =>
      step(
        {
          driver: async () => ({ kind: 'agent' }),
          session: (each) => {
            if (session === undefined) throw new Error('no session');
            return session.step(each);
          },
          trace: passthrough,
        },
        action,
        parent
      )
    );
    const relay = startRelay({
      gate: async () => undefined,
      targets: {},
      speech: 'http://127.0.0.1:1',
      apiKey: 'not-used',
      local: (name) => (name === routeName ? handler : undefined),
    });
    try {
      const script = () =>
        bridgeClient({
          relay: async () => ({ url: relay.url, token: relay.token }),
          keyHeader,
          send: (request) => fetch(request),
        });
      const first = await script()({ kind: 'open', url: at('/form') });
      const second = script();
      await second({
        kind: 'fill',
        target: { ref: ref(first, /textbox "User"/) },
        text: 'grace',
      });
      const after = await second({
        kind: 'click',
        target: { ref: ref(first, /button "Sign in"/) },
      });
      expect(after.snapshot).toContain('Hi grace');
      const wrong = bridgeClient({
        relay: async () => ({ url: relay.url, token: 'a guess' }),
        keyHeader,
        send: (request) => fetch(request),
      });
      await expect(wrong({ kind: 'snapshot' })).rejects.toThrow('HTTP 401');
    } finally {
      relay.stop();
    }
  }
);

test.skipIf(!available)(
  "a failed step's error shows the page as it is now, wrapped, with what happened since",
  async () => {
    await run({ kind: 'open', url: at('/form') });
    const failed = await run({ kind: 'click', target: { ref: 'e999' } }).then(
      () => '',
      (error: unknown) =>
        error instanceof Error ? error.message : String(error)
    );
    expect(failed).toContain('use the refs of the page as it is now');
    expect(failed).toContain('<untrusted_page_content>');
    expect(failed).toContain('Sign in');
  }
);

test.skipIf(!available)(
  'two steps sent at once run one after the other, each with its own page',
  async () => {
    await run({ kind: 'open', url: at('/form') });
    const [opened, read] = await Promise.all([
      run({ kind: 'open', url: at('/receipt') }),
      run({ kind: 'read' }),
    ]);
    expect(opened.snapshot).toContain('Download receipt');
    // The read waited for the open: it reads the page the open left.
    expect(read.text).toContain('Download receipt');
    expect(read.text).not.toContain('Sign in');
  }
);

test.skipIf(!available)(
  'type replaces what a field held, like fill, key by key',
  async () => {
    await run({ kind: 'open', url: at('/form') });
    await run({ kind: 'fill', target: { label: 'User' }, text: 'old' });
    await run({ kind: 'type', target: { label: 'User' }, text: 'ada' });
    const after = await run({
      kind: 'click',
      target: { role: 'button', name: 'Sign in' },
    });
    expect(after.snapshot).toContain('Hi ada');
    expect(after.snapshot).not.toContain('oldada');
  }
);

test.skipIf(!available)(
  'typing reads the key delay at each type step, so a changed setting holds from the next field on',
  async () => {
    let delay = 0;
    const typist = browserSession({
      endpoint,
      downloads: join(profile, 'downloads'),
      snapshots: join(profile, 'snapshots'),
      join,
      captureScreen: () => Promise.reject(new Error('no screen in this test')),
      keyDelayMs: () => Promise.resolve(delay),
    });
    try {
      await typist.step({ kind: 'open', url: at('/form') });
      const fast = await typist.step({
        kind: 'type',
        target: { label: 'User' },
        text: 'ada',
      });
      expect(fast.keyDelayMs).toBe(0);
      delay = 120;
      const started = Date.now();
      const slow = await typist.step({
        kind: 'type',
        target: { label: 'User' },
        text: 'ada',
      });
      expect(slow.keyDelayMs).toBe(120);
      // Three keys, two gaps or more between them.
      expect(Date.now() - started).toBeGreaterThanOrEqual(240);
    } finally {
      await typist.close();
    }
  }
);

test.skipIf(!available)(
  'a read that fails shows the page as it is now, like a failed action',
  async () => {
    await run({ kind: 'open', url: at('/form') });
    const failed = await run({ kind: 'read', target: { ref: 'e999' } }).then(
      () => '',
      (error: unknown) =>
        error instanceof Error ? error.message : String(error)
    );
    expect(failed).toContain('use the refs of the page as it is now');
    expect(failed).toContain('Sign in');
  }
);

test.skipIf(!available)(
  'a dialog answered elsewhere is no longer reported',
  async () => {
    // A URL no other tab has: an earlier test's tab may still show /danger.
    const url = at('/danger?answered-elsewhere');
    await run({ kind: 'open', url });
    // Another connection, as the owner's browser window is: it sees the dialog too.
    const other = await playwright.connectOverCDP(endpoint);
    const theirs = other
      .contexts()[0]
      ?.pages()
      .find((each) => each.url() === url);
    if (theirs === undefined) throw new Error('no tab for the page');
    const shown = new Promise<Dialog>((resolve) =>
      theirs.on('dialog', resolve)
    );
    const asked = await run({
      kind: 'click',
      target: { role: 'button', name: 'Delete' },
    });
    expect(asked.dialog?.type).toBe('confirm');
    await (await shown).dismiss();
    await other.close();
    const after = await run({ kind: 'snapshot' });
    expect(after.dialog).toBeUndefined();
    expect(after.snapshot).toContain('button "Delete"');
  }
);

test.skipIf(!available)(
  "a script's screenshot and upload can't follow a link out of its directories",
  async () => {
    const mine = join(profile, 'mine');
    const outside = join(profile, 'outside');
    await mkdir(mine, { recursive: true });
    await mkdir(outside, { recursive: true });
    await Bun.write(join(outside, 'secret.txt'), 'credentials');
    await Bun.write(join(mine, 'avatar.png'), 'not really a png');
    await symlink(join(outside, 'secret.txt'), join(mine, 'secret.txt'));
    await symlink(join(outside, 'shot.png'), join(mine, 'shot.png'));
    await symlink(outside, join(mine, 'away'));
    await link(join(outside, 'secret.txt'), join(mine, 'hard.txt'));
    await Bun.spawn(['mkfifo', join(mine, 'pipe')]).exited;
    const sandboxed = browserSession({
      endpoint,
      downloads: join(profile, 'downloads'),
      snapshots: join(profile, 'snapshots'),
      join,
      places: { writes: [mine], reads: [mine] },
      captureScreen: () => Promise.reject(new Error('no screen in this test')),
      keyDelayMs: () => Promise.resolve(defaultSettings.typingKeyDelayMs),
    });
    const go = (action: Step) =>
      step(
        {
          driver: async () => ({ kind: 'agent' }),
          session: sandboxed.step,
          trace: passthrough,
          places: { writes: [mine], reads: [mine] },
        },
        action
      );
    try {
      await go({ kind: 'open', url: at('/upload') });
      for (const path of [
        join(mine, 'shot.png'),
        join(mine, 'away/shot.png'),
        join(mine, 'hard.txt'),
        join(mine, 'pipe'),
      ])
        await expect(go({ kind: 'screenshot', path })).rejects.toThrow(
          /can't be opened|outside|hard link|isn't a file/
        );
      expect(await Bun.file(join(outside, 'secret.txt')).text()).toBe(
        'credentials'
      );
      expect(await Bun.file(join(outside, 'shot.png')).exists()).toBe(false);
      for (const path of [
        join(mine, 'secret.txt'),
        join(mine, 'away/secret.txt'),
        join(mine, 'hard.txt'),
        join(mine, 'pipe'),
      ])
        await expect(
          go({
            kind: 'upload',
            target: { role: 'button', name: 'Choose file' },
            paths: [path],
          })
        ).rejects.toThrow(/can't be opened|outside|hard link|isn't a file/);
      const uploaded = await go({
        kind: 'upload',
        target: { role: 'button', name: 'Choose file' },
        paths: [join(mine, 'avatar.png')],
      });
      expect(uploaded.snapshot).toContain('avatar.png');
      const shot = join(mine, 'real.png');
      await go({ kind: 'screenshot', path: shot });
      expect(await Bun.file(shot).exists()).toBe(true);
    } finally {
      await sandboxed.close();
    }
  },
  // Eight refused steps, each answered with the page as it is now: past the
  // suite's 30 s on a busy machine, and a timeout kills the shared Chromium.
  120_000
);

test.skipIf(!available)(
  "a dialog a script's withPage raises stays open for the session to answer",
  async () => {
    deleted = '';
    await run({ kind: 'open', url: at('/danger') });
    const { attach } = await run({ kind: 'page' });
    if (attach === undefined) throw new Error('no tab named');
    const attached = await connectTo(attach);
    // The script clicks; its own connection must not dismiss the confirm, and ends instead.
    await attached.page
      .getByRole('button', { name: 'Delete' })
      .click({ timeout: 5_000 })
      .catch(() => undefined);
    expect(attached.dialogOpened()).toBe(true);
    await attached.close().catch(() => undefined);
    const shown = await run({ kind: 'snapshot' });
    expect(shown.dialog?.type).toBe('confirm');
    const prompted = await run({ kind: 'dialog', accept: true });
    expect(prompted.dialog?.type).toBe('prompt');
    await run({ kind: 'dialog', accept: true, text: 'kept' });
    expect(deleted).toBe('kept');
  }
);

test.skipIf(!available)(
  'after its tab closes or its connection drops, the session carries on',
  async () => {
    if (session === undefined) throw new Error('no session');
    await run({ kind: 'open', url: at('/form') });
    const { tabs: open = [] } = await run({ kind: 'tabs' });
    const browser = await playwright.connectOverCDP(endpoint);
    for (const page of browser.contexts()[0]?.pages() ?? []) await page.close();
    await browser.close();
    expect(open.length).toBeGreaterThan(0);
    const fresh = await run({ kind: 'open', url: at('/form') });
    expect(fresh.snapshot).toContain('textbox "User"');
    await session.close();
    const again = await run({ kind: 'snapshot' });
    expect(again.snapshot).toContain('textbox "User"');
  }
);

test.skipIf(!available)(
  "a token's field is masked in the snapshot, and its ref still reads the real value in the agent's process",
  async () => {
    const opened = await run({ kind: 'open', url: at('/token') });
    expect(opened.snapshot).not.toContain('abcdefghijklmnop');
    const value = await session?.read({
      ref: ref(opened, /textbox "Bot token"/),
    });
    expect(value).toBe(`${'xoxb-'}1234567890-abcdefghijklmnopqrstuvwx`);
  }
);

test.skipIf(!available)(
  'the tab the agent works in is brought to the screen, never left behind another',
  async () => {
    await run({ kind: 'open', url: at('/form') });
    const browser = await playwright.connectOverCDP(endpoint);
    const context = browser.contexts()[0];
    const agentTab = context
      ?.pages()
      .find((each) => each.url() === at('/form'));
    if (context === undefined || agentTab === undefined)
      throw new Error('no page');
    // Another tab in front of it, as Chrome's own first tab or a stray
    // connection leaves one: not a tab the session opened or switched to.
    const other = context.pages().find((each) => each !== agentTab);
    const front = other ?? (await context.newPage());
    if (other === undefined)
      await run({
        kind: 'switchTab',
        index: context.pages().indexOf(agentTab),
      });
    await front.bringToFront();
    // Chromium lists its tabs most recently shown first, headless too (where
    // every tab reports itself visible).
    const shown = async () => {
      const listed = (await (await fetch(`${endpoint}/json/list`)).json()) as {
        readonly type: string;
        readonly url: string;
      }[];
      return listed.find((target) => target.type === 'page')?.url;
    };
    expect(await shown()).not.toBe(at('/form'));

    await run({ kind: 'read' });
    expect(await shown()).toBe(at('/form'));
    await browser.close();
  }
);

test.skipIf(!available)(
  'fillSecret injects a secret directly via CDP Input.insertText, hides it in the snapshot, blacks it out in screenshots, and fails on an uneditable field',
  async () => {
    if (session === undefined) throw new Error('no session');
    await run({ kind: 'open', url: at('/pay') });
    const secret = 'direct-cdp-secret-99';
    const seen = await session.fillSecret({ label: 'Note' }, secret);
    expect(seen.snapshot).not.toContain(secret);
    expect(seen.snapshot).toContain('…[redacted vault secret]');

    const { browser, tab } = await tabAt('/pay');
    expect(await tab.inputValue('#note')).toBe(secret);
    await browser.close();

    // The filled field is marked secret so screenshots black it out.
    const shotPath = join(profile, 'fill-secret-note.png');
    const shot = await run({
      kind: 'screenshot',
      path: shotPath,
      element: { label: 'Note' },
    });
    expect(shot.shot?.masked).toBeGreaterThanOrEqual(2);
    expect(await allBlack(await Bun.file(shotPath).bytes())).toBe(true);

    // A read-only field rejects the insertion without echoing the secret.
    await run({ kind: 'open', url: at('/token') });
    const err = await session
      .fillSecret({ label: 'Bot token' }, 'should-not-echo-secret')
      .then(
        () => 'ok',
        (error: unknown) =>
          error instanceof Error ? error.message : String(error)
      );
    expect(err).toContain('nothing_filled:');
    expect(err).not.toContain('should-not-echo-secret');
  }
);
