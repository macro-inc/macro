import { expect, test } from 'bun:test';
import { refusal } from '../../guard.ts';
import { browserReason, drivesBrowserDirectly } from '../browser.ts';
import { guards } from '../index.ts';

const script = (code: string) =>
  drivesBrowserDirectly({
    tool: 'mcp__capabilities__RunCapabilityScript',
    input: { code },
    cwd: '/home/agent',
    environment: {},
  });
const bash = (command: string, environment: Record<string, string> = {}) =>
  drivesBrowserDirectly({
    tool: 'Bash',
    input: { command },
    cwd: '/home/agent',
    environment,
  });

test("a script that connects to the agent's browser itself is refused, however it gets there", () => {
  for (const code of [
    `import { chromium } from "playwright-core";\nconst b = await chromium.connectOverCDP(context.browser.config.endpoint);`,
    'const b = await chromium.connectOverCDP("http://127.0.0.1:9223");',
    `const v = await (await fetch("http://127.0.0.1:9223/json/version")).json(); new WebSocket(v.webSocketDebuggerUrl);`,
    'import puppeteer from "puppeteer-core"; await puppeteer.connect({ browserURL: url });',
    'const page = await (await chromium.connect(ws)).newPage();',
    'const cdp = await page.context().newCDPSession(page);',
    'await $`agent-browser --cdp 9223 snapshot`;',
    'const { page } = await context.browser.attach({ endpoint, targetId });',
    'await context.browser.withTab(async (tab) => tab.goto(url));',
    'const url = process.env.MUPPET_BROWSER_CDP_URL;',
  ])
    expect([code, script(code)]).toEqual([code, browserReason]);
});

test('a script that drives the browser through the capability, withPage included, goes through', () => {
  for (const code of [
    `import { type Script } from "/agent/script.ts";\nimport { openPage, click, withPage } from "@macro-inc/teammate/behavior/capabilities/browser/index.ts";\nexport async function main({ context }: Script) {\n  const s = await openPage(context, { url: "https://example.com" });\n  await click(context, { ref: "e3" });\n  return withPage(context, { run: async (page) => page.locator("tr").count() });\n}`,
    'const rows = await withPage(context, { run: (page) => page.evaluate(() => document.title) });',
  ])
    expect(script(code)).toBeUndefined();
});

test("a shell or a file may use a browser of its own, never this agent's", () => {
  // A project's own end-to-end tests launch and drive their own browser.
  expect(bash('bunx playwright test --project=chromium')).toBeUndefined();
  expect(bash('grep -rn connectOverCDP src/')).toBeUndefined();
  expect(
    drivesBrowserDirectly({
      tool: 'Write',
      input: {
        file_path: '/work/e2e.ts',
        content: 'await chromium.connectOverCDP(process.env.CDP_URL)',
      },
      cwd: '/work',
      environment: {},
    })
  ).toBeUndefined();
  // This agent's browser, by address or by its variable, is refused anywhere.
  expect(bash('curl -s http://127.0.0.1:9223/json/version')).toBe(
    browserReason
  );
  expect(bash('bun -e "connect(\'localhost:9223\')"')).toBe(browserReason);
  expect(bash('echo $MUPPET_BROWSER_CDP_URL')).toBe(browserReason);
  expect(
    bash('curl -s http://127.0.0.1:9555/json', {
      MUPPET_BROWSER_CDP_URL: 'http://127.0.0.1:9555',
    })
  ).toBe(browserReason);
  expect(
    bash('curl -s http://127.0.0.1:9223/', {
      MUPPET_BROWSER_CDP_URL: 'http://127.0.0.1:9555',
    })
  ).toBeUndefined();
});

test('the guard is one of the agent’s guards, and its reason points at the capability', () => {
  expect(
    refusal(guards, {
      tool: 'mcp__capabilities__RunCapabilityScript',
      input: { code: 'chromium.connectOverCDP("http://127.0.0.1:9223")' },
      cwd: '/home/agent',
      environment: {},
    })
  ).toBe(`browser-devtools: ${browserReason}`);
  expect(browserReason).toContain('withPage');
});

test("the captcha solver's page, the endpoint on the context, muppet's withTab and a destructured attach are refused in a script", () => {
  for (const code of [
    'await context.captcha.withPage(async (page) => page.click("#delete"));',
    'await withTab(context.browserEndpoint, async (tab) => tab.goto(url));',
    'import { withTab } from "@macro-inc/muppet/utilities/browser";',
    'const { attach } = context.browser;',
  ])
    expect([code, script(code)]).toEqual([code, browserReason]);
});

test("the agent's own capabilities can't connect to its browser either, while reading or editing other code that mentions it can", () => {
  const write = (file_path: string, content: string, tool = 'Write') =>
    drivesBrowserDirectly({
      tool,
      input: { file_path, content },
      cwd: '/home/agent/workspace',
      environment: {},
    });
  expect(
    write(
      '/home/agent/workspace/capabilities/scrape/index.ts',
      'const b = await chromium.connectOverCDP(process.env.MUPPET_BROWSER_CDP_URL);'
    )
  ).toBe(browserReason);
  expect(
    write('/work/tool/run.ts', 'await fetch("http://127.0.0.1:9223/json")')
  ).toBe(browserReason);
  expect(
    write('/work/docs/notes.md', 'The agent browser is MUPPET_BROWSER_CDP_URL.')
  ).toBeUndefined();
  expect(
    drivesBrowserDirectly({
      tool: 'Grep',
      input: { pattern: 'MUPPET_BROWSER_CDP_URL' },
      cwd: '/home/agent',
      environment: {},
    })
  ).toBeUndefined();
});

test('a destructuring is refused only when it takes attach or withTab from the browser itself, over lines too', () => {
  expect(script('const {\n  attach,\n} = context.browser;')).toBe(
    browserReason
  );
  expect(
    script('const { attach } = files;\nconst current = app.browser;')
  ).toBeUndefined();
});

test("a project's own capabilities directory isn't the agent's", () => {
  expect(
    drivesBrowserDirectly({
      tool: 'Write',
      input: {
        file_path: '/work/capabilities/e2e.ts',
        content: 'await chromium.connectOverCDP(process.env.CDP_URL);',
      },
      cwd: '/home/agent/workspace',
      environment: {},
    })
  ).toBeUndefined();
  expect(
    drivesBrowserDirectly({
      tool: 'Write',
      input: {
        file_path: 'capabilities/scrape/index.ts',
        content: 'await chromium.connectOverCDP(process.env.CDP_URL);',
      },
      cwd: '/home/agent/workspace',
      environment: {},
    })
  ).toBe(browserReason);
});

test('an edit that removes a direct connection to the browser is allowed; one that adds it is not', () => {
  const edit = (old_string: string, new_string: string) =>
    drivesBrowserDirectly({
      tool: 'Edit',
      input: { file_path: '/work/tool/run.ts', old_string, new_string },
      cwd: '/home/agent/workspace',
      environment: {},
    });
  expect(
    edit(
      'await fetch("http://127.0.0.1:9223/json")',
      'await openPage(context, { url })'
    )
  ).toBeUndefined();
  expect(
    edit(
      'await openPage(context, { url })',
      'await fetch("http://localhost:9223/json")'
    )
  ).toBe(browserReason);
});
