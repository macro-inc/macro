import { expect, test } from 'bun:test';
import type { ToolCall } from '../guard.ts';
import { refusal } from '../guard.ts';
import { guards } from '../guards/index.ts';
import { replyRunReason } from '../guards/reply-run.ts';

const reply = { name: 'conversations', payload: {} };
const task = { name: 'schedules', payload: {} };

const call = (
  tool: string,
  input: object,
  event: ToolCall['event'] | 'outside' = reply
): ToolCall => ({
  tool,
  input,
  cwd: '/agent',
  environment: {},
  ...(event === 'outside' ? {} : { event }),
});

const script = (source: string) => call('RunCapabilityScript', { source });

const refused = (made: ToolCall): boolean =>
  refusal(guards, made)?.startsWith('reply-run: ') === true;

test('a reply run may not drive the browser, a CAPTCHA or the desktop, by any route', () => {
  for (const made of [
    script(
      "import { openPage } from '../behavior/capabilities/browser/index.ts';\nexport const main = ({ context }: Script) => openPage(context, { url: 'https://example.com' });"
    ),
    script(
      "import { solveCaptcha } from '/agent/behavior/capabilities/captcha/index.ts';"
    ),
    script(
      'export const main = async ({ context }: Script) => context.browser.withTab(async () => 1);'
    ),
    script(
      'export const main = async ({ context }: Script) => { const { captcha } = context; return captcha; };'
    ),
    call('mcp__computer-use-linux__left_click', { x: 1, y: 2 }),
    call('bash', { command: 'bin/agent openPage \'{"url":"https://x"}\'' }),
    call('bash', { command: 'cd /agent && bun cli.ts solveCaptcha' }),
    call('bash', { command: 'bin/agent exec /tmp/s.ts' }),
    script(
      "export const main = async ({ context }: Script) => context['browser'].withTab(async () => 1);"
    ),
    script(
      "export const main = async ({ context }: Script) => { await context.chat.send('c', `I'm on it, see https://x.y`); 'a'.replace(/'/g, ''); return context.browser.withTab(async () => 1); };"
    ),
    script(
      "const { solveCaptcha } = await import('../capabilities/captcha/index.ts');"
    ),
    call('bash', { command: 'sleep 600', timeout: 600 }),
    call('bash', { command: 'sleep 600 &' }),
    call('bash', { command: '(sleep 600) &' }),
    call('bash', { command: '{ sleep 600; } &' }),
    call('bash', { command: 'cd /agent && bin/agent listLater & wait' }),
  ])
    expect(refused(made)).toBe(true);
  expect(
    refusal(guards, call('mcp__computer-use-linux__click', { x: 1, y: 1 }))
  ).toBe(`reply-run: ${replyRunReason}`);
});

test('a reply run still reads, posts and hands work over', () => {
  for (const made of [
    script(
      "import { postMessage } from '../behavior/capabilities/chat/index.ts';\nimport { doLater } from '../behavior/capabilities/later/index.ts';"
    ),
    script('// talks about the browser in a comment only'),
    script(
      "// context.browser would drive it\nexport const main = async ({ context }: Script) => context.chat.send('c', 'use context.browser later');"
    ),
    script(
      "/* { browser } = context */ export const main = async ({ context }: Script) => context.chat.send('c', `use context.browser later`);"
    ),
    call('bash', { command: 'sleep 1 && git status &> /dev/null' }),
    call('DescribeCapabilities', { names: ['browser'] }),
    call('bash', { command: 'bin/agent listLater' }),
    call('bash', { command: 'git log -1', timeout: 30 }),
    call('read', { path: '/agent/AGENT.md' }),
  ])
    expect(refused(made)).toBe(false);
});

test('every other run may use the computer', () => {
  for (const event of [task, 'outside'] as const)
    expect(
      refused(call('mcp__computer-use-linux__left_click', {}, event))
    ).toBe(false);
  expect(
    refused(
      call(
        'RunCapabilityScript',
        {
          source:
            "import { openPage } from '../behavior/capabilities/browser/index.ts';",
        },
        task
      )
    )
  ).toBe(false);
});
