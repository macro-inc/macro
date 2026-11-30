import { expect, test } from 'bun:test';
import type { Tab } from '@macro-inc/muppet/utilities/browser';
import type { Trace } from '../../../agent/claude.ts';
import { hostOf, mostText, type Step, step } from '../browse.ts';
import type { Driver } from '../driver.ts';

/** A tab that records what was done to it. */
const fakeTab = (page = 'Hello') => {
  const done: string[] = [];
  let at = 'about:blank';
  const tab: Tab = {
    goto: async (url) => {
      done.push(`goto ${url}`);
      at = url;
    },
    url: () => at,
    title: async () => 'A title',
    text: async (selector) => {
      done.push(`text ${selector ?? 'body'}`);
      return page;
    },
    click: async (target) => {
      done.push(`click ${JSON.stringify(target)}`);
    },
    fill: async (selector, text) => {
      done.push(`fill ${selector} ${text}`);
    },
    paste: async (selector) => {
      done.push(`paste ${selector}`);
    },
    press: async (key) => {
      done.push(`press ${key}`);
    },
    screenshot: async (path) => {
      done.push(`screenshot ${path}`);
    },
    fullscreen: async () => {
      done.push('fullscreen');
    },
  };
  return { tab, done };
};

/** A trace that keeps each span's name and fields. */
const recording = () => {
  const spans: { name: string; fields: Record<string, unknown> }[] = [];
  const trace: Trace = (name, run) => {
    const fields: Record<string, unknown> = {};
    spans.push({ name, fields });
    return run({
      set: (key, value) => {
        fields[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  return { spans, trace };
};

/** A browser whose newest tab is `tab`, driven by `driving`. */
const ports = (
  tab: Tab,
  trace: Trace,
  driving: Driver = { kind: 'agent' }
) => ({
  driver: async () => driving,
  withTab: <Value>(use: (tab: Tab) => Promise<Value>) => use(tab),
  trace,
});

test('a login: open, type the user, paste the password, click; each a span with only kind, host and outcome', async () => {
  const { tab, done } = fakeTab();
  const { spans, trace } = recording();
  const steps: Step[] = [
    { kind: 'open', url: 'https://example.com/login?token=secret' },
    { kind: 'type', selector: '#user', text: 'agent@example.com' },
    { kind: 'paste', selector: '#password' },
    { kind: 'click', text: 'Sign in' },
  ];
  for (const action of steps) await step(ports(tab, trace), action);
  expect(done).toEqual([
    'goto https://example.com/login?token=secret',
    'fill #user agent@example.com',
    'paste #password',
    'click {"kind":"click","text":"Sign in"}',
  ]);
  expect(spans.map(({ name }) => name)).toEqual([
    'browser.step',
    'browser.step',
    'browser.step',
    'browser.step',
  ]);
  expect(spans[0]?.fields).toEqual({
    'browser.step': 'open',
    'browser.host': 'example.com',
    'computer.family': 'browser',
    'computer.action': 'open',
    'computer.driver': 'agent',
    'computer.outcome': 'ok',
  });
  // Nothing typed, no path or query, no page text.
  expect(JSON.stringify(spans)).not.toContain('agent@example.com');
  expect(JSON.stringify(spans)).not.toContain('token');
});

test('a read is wrapped as untrusted data and capped', async () => {
  const { tab } = fakeTab('x'.repeat(mostText + 100));
  const { trace } = recording();
  const read = await step(ports(tab, trace), { kind: 'read' });
  expect(read.text).toStartWith('<untrusted_page_content>');
  expect(read.text).toContain('x'.repeat(mostText));
  expect(read.text).not.toContain('x'.repeat(mostText + 1));
  expect(read.title).toBe('A title');
});

test('only web pages open, and a failed step is a failed span', async () => {
  const { tab, done } = fakeTab();
  const { spans, trace } = recording();
  for (const url of ['file:///etc/passwd', 'chrome://settings', 'javascript:1'])
    await expect(
      step(ports(tab, trace), { kind: 'open', url })
    ).rejects.toThrow('only http and https');
  expect(done).toEqual([]);
  expect(
    spans.every(({ fields }) => fields['computer.outcome'] === 'error')
  ).toBe(true);
});

test('while the owner drives the screen, a step is blocked: it never touches the tab, and its span says why without who', async () => {
  const { tab, done } = fakeTab();
  const { spans, trace } = recording();
  await expect(
    step(ports(tab, trace, { kind: 'owner' }), {
      kind: 'type',
      selector: '#message',
      text: 'hello from the agent',
    })
  ).rejects.toThrow('your owner is driving your screen');
  expect(done).toEqual([]);
  expect(spans[0]?.fields).toEqual({
    'browser.step': 'type',
    'computer.family': 'browser',
    'computer.action': 'type',
    'computer.driver': 'owner',
    'computer.outcome': 'blocked_owner_control',
  });
  expect(JSON.stringify(spans)).not.toContain('hello from the agent');
  expect(JSON.stringify(spans)).not.toContain('#message');
});

test('while the CAPTCHA solver holds the browser, a step is blocked, without its solve id', async () => {
  const { tab, done } = fakeTab();
  const { spans, trace } = recording();
  await expect(
    step(ports(tab, trace, { kind: 'solver', solveId: 'solve-123' }), {
      kind: 'read',
    })
  ).rejects.toThrow('CAPTCHA solver');
  expect(done).toEqual([]);
  expect(spans[0]?.fields['computer.outcome']).toBe('blocked_solver');
  expect(spans[0]?.fields['computer.driver']).toBe('solver');
  expect(JSON.stringify(spans)).not.toContain('solve-123');
});

test('a browser that never answers is unavailable, not a failed step', async () => {
  const { spans, trace } = recording();
  const failures: string[] = [];
  const unreachable: Trace = (name, run) =>
    trace(name, (span) =>
      run({ ...span, fail: (category) => failures.push(category) })
    );
  await expect(
    step(
      {
        driver: async () => ({ kind: 'agent' }),
        withTab: async () => {
          throw new Error('connect ECONNREFUSED 127.0.0.1:9223');
        },
        trace: unreachable,
      },
      { kind: 'open', url: 'https://example.com/' }
    )
  ).rejects.toThrow('ECONNREFUSED');
  expect(spans[0]?.fields['computer.outcome']).toBe('unavailable');
  expect(failures).toEqual(['browser_unavailable']);
  expect(JSON.stringify(spans)).not.toContain('example.com');
});

test("a span's host is only the host", () => {
  expect(hostOf('https://user:pw@mail.example.com:8443/a?b#c')).toBe(
    'mail.example.com:8443'
  );
  expect(hostOf('not a url')).toBe('');
});
