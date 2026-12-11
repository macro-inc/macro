import '../polyfills/prism';
import { describe, expect, it } from 'bun:test';
import app from '../index';
import { sameSecret } from './same-secret';

describe('sameSecret', () => {
  it('accepts only the exact secret', () => {
    expect(sameSecret('k'.repeat(40), 'k'.repeat(40))).toBe(true);
    expect(sameSecret('k'.repeat(39), 'k'.repeat(40))).toBe(false);
    expect(sameSecret(`${'k'.repeat(39)}x`, 'k'.repeat(40))).toBe(false);
    expect(sameSecret('', 'k'.repeat(40))).toBe(false);
  });
});

describe('internal auth', () => {
  const status = async (
    key: string | undefined,
    env: { INTERNAL_AUTH_KEY?: string } = { INTERNAL_AUTH_KEY: 'test-key' }
  ) =>
    (
      await app.request(
        '/internal/health',
        { headers: key === undefined ? {} : { 'x-internal-auth-key': key } },
        env
      )
    ).status;

  it('accepts the internal key and rejects anything else', async () => {
    expect(await status('test-key')).not.toBe(401);
    expect(await status(undefined)).toBe(401);
    expect(await status('test-ke')).toBe(401);
    expect(await status('test-keyx')).toBe(401);
  });

  it('stays closed when no key is configured', async () => {
    expect(await status('', {})).toBe(401);
    expect(await status('anything', {})).toBe(401);
  });
});
