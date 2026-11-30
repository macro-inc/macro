import { err, ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  sessionCreation: vi.fn(),
  attrs: new Map<string, unknown>(),
}));

vi.mock('@service-auth/client', () => ({
  authServiceClient: { sessionCreation: mocks.sessionCreation },
}));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: {
    span: (_name: string, run: (span: unknown) => unknown) =>
      run({
        setAttr: (key: string, value: unknown) => mocks.attrs.set(key, value),
      }),
  },
}));

const { mintAppSessionCode } = await import('./app-session-code');

const HANDOFF = {
  challenge: 'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
  handoffId: '01938f2e-7c4a-7b3e-9a51-2f6d8c0e4b17',
  savedAt: 0,
  signedOut: true,
};

describe('mintAppSessionCode', () => {
  beforeEach(() => {
    mocks.attrs.clear();
    vi.spyOn(console, 'error').mockImplementation(() => {});
  });

  it('returns the minted code', async () => {
    mocks.sessionCreation.mockResolvedValueOnce(ok({ sessionCode: 'code' }));
    expect(await mintAppSessionCode(HANDOFF)).toBe('code');
    expect(mocks.attrs.get('auth.app_handoff.outcome')).toBe('minted');
    expect(mocks.attrs.get('auth.app_handoff.id')).toBe(HANDOFF.handoffId);
  });

  it('does not call an answer without a code a mint', async () => {
    // What an auth service that predates bound codes answers.
    mocks.sessionCreation.mockResolvedValueOnce(ok({}));
    expect(await mintAppSessionCode(HANDOFF)).toBeUndefined();
    expect(mocks.attrs.get('auth.app_handoff.outcome')).toBe('no_code');
  });

  it('reports a failed request', async () => {
    mocks.sessionCreation.mockResolvedValueOnce(
      err([{ code: 'UNAUTHORIZED', message: 'Unauthorized access' }])
    );
    expect(await mintAppSessionCode(HANDOFF)).toBeUndefined();
    expect(mocks.attrs.get('auth.app_handoff.outcome')).toBe('failed');
  });
});
