import { expect, test } from 'bun:test';
import {
  day,
  fakeBrowser,
  fakeChat,
  fakeContext,
  fakeMailbox,
  fakeShell,
  fixedClock,
  memoryDisk,
  page,
  ran,
} from '../index.ts';

test('a file is modified when the clock said, so age can be tested by moving it', async () => {
  const clock = fixedClock('2026-12-01T00:00:00Z');
  const disk = memoryDisk({}, clock);
  await disk.write('/a', 'x');
  clock.advance(day);
  await disk.write('/b', 'y');
  expect((await disk.modified('/a'))?.toString()).toBe('2026-12-01T00:00:00Z');
  expect((await disk.modified('/b'))?.toString()).toBe('2026-12-02T00:00:00Z');
  expect(await disk.modified('/missing')).toBeUndefined();
});

test('create refuses a file that is there, remove takes a directory, list names what is in it', async () => {
  const disk = memoryDisk({ '/d/one': '1', '/d/sub/two': '2' });
  expect(await disk.create('/d/one', 'again')).toBe(false);
  expect(await disk.create('/d/three', '3')).toBe(true);
  expect(await disk.list('/d')).toEqual(['one', 'sub', 'three'].sort());
  await disk.remove('/d/sub');
  expect(await disk.list('/d')).toEqual(['one', 'three']);
});

test('the shell runs nothing and says what it was asked', async () => {
  const shell = fakeShell((argv) =>
    argv[0] === 'git' ? ran(0, 'main\n') : undefined
  );
  expect((await shell.run(['git', 'branch'])).stdout).toBe('main\n');
  expect((await shell.run(['ls'])).code).toBe(0);
  expect(shell.commands).toEqual([['git', 'branch'], ['ls']]);
});

test('a fake context has paths, a moving clock and no Macro until a test gives one', async () => {
  const context = fakeContext({ start: '2026-12-01T10:00:00Z' });
  expect(context.state.memory('shared')).toBe('/agent/state/memory/shared');
  context.clock.advance(day);
  expect(context.clock.now().toString()).toBe('2026-12-02T10:00:00Z');
  await context.log.event('wakes', { n: 1 });
  expect(context.disk.files.get('/agent/state/log/wakes.jsonl')).toContain(
    '"n":1'
  );
  await expect(context.macro()).rejects.toThrow(
    "didn't expect the context's Macro"
  );
  const own = fakeContext({ environment: async () => ({ A: '1' }) });
  expect(await own.environment()).toEqual({ A: '1' });
});

test('the chat fake records what the agent says and serves the scene a test sets', async () => {
  const chat = fakeChat({ decided: { addressed: 0.9 } });
  chat.lines.set('c1', [
    {
      id: 'm1',
      from: 'Lee',
      sender_id: 'macro|lee@example.com',
      at: '2026-12-01T09:00:00Z',
      text: 'hi',
    },
    {
      id: 'm2',
      from: 'Lee',
      sender_id: 'macro|lee@example.com',
      at: '2026-12-01T09:05:00Z',
      text: 'again',
    },
  ]);
  expect(
    (await chat.since('c1', '2026-12-01T09:01:00Z')).map(({ id }) => id)
  ).toEqual(['m2']);
  await chat.dm('macro|lee@example.com', 'hello');
  await chat.reply('c1', 'm1', 'on it');
  expect(chat.said).toEqual([
    { kind: 'dm', userId: 'macro|lee@example.com', text: 'hello' },
    { kind: 'reply', channelId: 'c1', root: 'm1', text: 'on it' },
  ]);
  expect(await chat.decide({}, { addressed: 'q', other: 'q' })).toEqual({
    addressed: 0.9,
    other: 0,
  });
});

test('the mailbox fake delivers nothing and records sends; a reply goes to the sender', async () => {
  const mailbox = fakeMailbox('sam@example.com');
  mailbox.inbox.set('in-1', {
    id: 'in-1',
    direction: 'inbound',
    threadId: undefined,
    at: undefined,
    injectionRisk: 'none',
    untrusted: {
      from: 'lee@example.com',
      to: ['sam@example.com'],
      cc: [],
      subject: 'Hello',
      text: 'Hi Sam',
    },
  });
  expect((await mailbox.list({})).messages.map(({ id }) => id)).toEqual([
    'in-1',
  ]);
  await mailbox.reply('in-1', { text: 'Thanks', purpose: 'answer' });
  expect(mailbox.sent).toEqual([
    { to: ['lee@example.com'], subject: 'Re: Hello', text: 'Thanks' },
  ]);
  await expect(mailbox.read('nope')).rejects.toThrow('no message nope');
});

test('the browser fake shows what a test says and records the steps', async () => {
  const browser = fakeBrowser((step) =>
    step.kind === 'open' ? page({ url: step.url, title: 'Login' }) : undefined
  );
  expect(
    (await browser.step({ kind: 'open', url: 'https://x.test/login' })).title
  ).toBe('Login');
  expect((await browser.step({ kind: 'snapshot' })).title).toBe('Example');
  expect(browser.steps.map(({ kind }) => kind)).toEqual(['open', 'snapshot']);
});
