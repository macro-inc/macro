/**
 * The real thing: the area's session on a Chromium, over a local site.
 * Runs when `chromium` is on PATH (the agent's image has it).
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, type Running } from '@macro-inc/muppet/utilities/browser';
import { chromium as playwright } from 'playwright-core';
import { passthrough } from '../../../agent/claude.ts';
import { keyHeader, startRelay } from '../../../context/relay.ts';
import { bridgeClient, bridgeHandler, routeName } from '../bridge.ts';
import { type Step, type Stepped, step } from '../browse.ts';
import { connectTo } from '../context.ts';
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
    const events =
      got.events ?? (await run({ kind: 'wait', ms: 500 })).events ?? '';
    const saved = events.match(/download saved: (\S+)/)?.[1];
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
    await browser.close();
  }
);

test.skipIf(!available)(
  'a screenshot is a PNG at the path asked for',
  async () => {
    const shot = join(profile, 'page.png');
    const stepped = await run({ kind: 'screenshot', path: shot });
    expect(stepped.path).toBe(shot);
    expect([...(await Bun.file(shot).bytes()).subarray(1, 4)]).toEqual([
      0x50, 0x4e, 0x47,
    ]);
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
    const opened = await run({ kind: 'open', url: at('/form') });
    const [filled, read] = await Promise.all([
      run({
        kind: 'fill',
        target: { ref: ref(opened, /textbox "User"/) },
        text: 'lin',
      }),
      run({ kind: 'read' }),
    ]);
    expect(filled.snapshot).toContain('textbox "User"');
    expect(read.text).toContain('Sign in');
  }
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
