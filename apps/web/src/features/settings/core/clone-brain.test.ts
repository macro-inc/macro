import { describe, expect, it } from 'vitest';
import {
  cloneCommand,
  cloneDirectory,
  minutesLeft,
  settle,
} from './clone-brain';

describe('cloneDirectory', () => {
  it('names the clone after the agent', () => {
    expect(cloneDirectory('Ada Lovelace')).toBe('ada-lovelace-brain');
    expect(cloneDirectory('  Zoë / "QA" bot!  ')).toBe('zoe-qa-bot-brain');
  });

  it('falls back when nothing of the name is left', () => {
    expect(cloneDirectory('🤖')).toBe('agent-brain');
    expect(cloneDirectory('')).toBe('agent-brain');
  });
});

describe('cloneCommand', () => {
  it('clones the URL into the named directory', () => {
    // Built, not written out: a URL with a password reads as an email.
    const token = 'mct_abc';
    const url = `https://x:${token}@gateway.macro.com/agent-git/ada.git`;
    expect(cloneCommand(url, 'Ada')).toBe(`git clone ${url} ada-brain`);
  });
});

describe('minutesLeft and settle', () => {
  const expiresAt = 10 * 60_000;

  it('rounds up and stops at zero', () => {
    expect(minutesLeft(expiresAt, 0)).toBe(10);
    expect(minutesLeft(expiresAt, 60_001)).toBe(9);
    expect(minutesLeft(expiresAt, expiresAt - 1)).toBe(1);
    expect(minutesLeft(expiresAt, expiresAt)).toBe(0);
    expect(minutesLeft(expiresAt, expiresAt + 5)).toBe(0);
  });

  it('forgets a copied token once it expires', () => {
    const copied = { kind: 'copied', expiresAt } as const;
    expect(settle(copied, expiresAt - 1)).toBe(copied);
    expect(settle(copied, expiresAt)).toEqual({ kind: 'idle' });
    expect(settle({ kind: 'failed' }, expiresAt)).toEqual({ kind: 'failed' });
  });
});
