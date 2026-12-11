import { describe, expect, it } from 'vitest';
import type { Bindings } from '../env';
import traces from './traces';

const ADMIN = 'admin-key-for-tests';
const INTERNAL = 'internal-key-for-tests';
// getEnv caches the first env it sees, so every request uses this one.
const bindings = {
  ANTHROPIC_API_KEY: 'a',
  CEREBRAS_API_KEY: 'c',
  OPENAI_API_KEY: 'o',
  SYNC_WS_BASE: 'ws://sync',
  TRACE_ADMIN_KEY: ADMIN,
  INTERNAL_API_KEY: INTERNAL,
  // Unbound: an authorized request reaches the handler and gets 503.
  TRACES_DB: undefined,
} satisfies Partial<Bindings>;

const status = async (headers: Record<string, string>) =>
  (await traces.request('/doc-1', { headers }, bindings)).status;

describe('traces auth', () => {
  it('lets the admin bearer and the internal key through', async () => {
    expect(await status({ Authorization: `Bearer ${ADMIN}` })).toBe(503);
    expect(await status({ 'x-internal-auth-key': INTERNAL })).toBe(503);
  });

  it('rejects missing, wrong, prefixed and swapped keys', async () => {
    expect(await status({})).toBe(401);
    expect(await status({ Authorization: 'Bearer wrong' })).toBe(401);
    expect(await status({ Authorization: `Bearer ${ADMIN}x` })).toBe(401);
    expect(await status({ Authorization: ADMIN })).toBe(401);
    expect(await status({ 'x-internal-auth-key': INTERNAL.slice(1) })).toBe(
      401
    );
    expect(await status({ 'x-internal-auth-key': ADMIN })).toBe(401);
    expect(await status({ Authorization: `Bearer ${INTERNAL}` })).toBe(401);
  });
});
