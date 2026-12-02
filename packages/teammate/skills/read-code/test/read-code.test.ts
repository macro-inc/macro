import { expect, test } from 'bun:test';
import type { Listed } from '../../../behavior/capabilities/skills/library.ts';
import { replay } from '../../../behavior/capabilities/skills/replay.ts';
import { readCode } from '../skill.ts';

const skills: readonly Listed[] = [{ source: 'macro', skill: readCode }];
const at = '2026-12-01T12:00:00Z';
const since = '2026-12-01T11:59:00Z';

test('reads the newest code from the sender', async () => {
  const replayed = await replay(skills, {
    skill: 'read-code',
    input: { from: 'linear', since },
    at,
    steps: [
      {
        call: 'mailbox.code',
        query: { from: 'linear', since },
        result: '482913',
      },
    ],
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: { code: '482913' },
  });
});

test('reads a link when asked for one', async () => {
  const replayed = await replay(skills, {
    skill: 'macro/read-code',
    input: { since, want: 'link' },
    at,
    steps: [
      {
        call: 'mailbox.link',
        query: { since },
        result: 'https://linear.app/auth/magic?token=abc',
      },
    ],
  });
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: { link: 'https://linear.app/auth/magic?token=abc' },
  });
});

test('is blocked when nothing arrives', async () => {
  const replayed = await replay(skills, {
    skill: 'read-code',
    input: { since },
    at,
    steps: [{ call: 'mailbox.code', query: { since }, result: undefined }],
  });
  expect(replayed.ran.outcome).toEqual({
    kind: 'blocked',
    reason: 'no code arrived in your mailbox',
  });
});

test('never touches the browser or the vault', () => {
  expect(readCode.needs).toEqual({ mailbox: ['read'] });
});
