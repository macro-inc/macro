import { ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  platformFetch: vi.fn(),
  platform: { current: 'web' },
  syncLoginStorage: vi.fn(),
  sessionLoginVerified: vi.fn(),
  attrs: new Map<string, unknown>(),
}));

vi.mock('@core/util/platformFetch', () => ({
  platformFetch: mocks.platformFetch,
}));
vi.mock('@core/util/platform', () => ({
  isPlatform: (target: string) => target === mocks.platform.current,
}));
vi.mock('@core/util/cookies', () => ({
  syncLoginStorage: mocks.syncLoginStorage,
}));
vi.mock('@core/constant/servers', () => ({
  SERVER_HOSTS: { 'auth-service': 'https://auth.example.com' },
}));
vi.mock('@app/lib/analytics/metaClickIds', () => ({
  appendMetaClickIds: () => {},
  metaClickHeaders: () => ({}),
}));
vi.mock('@service-auth/client', () => ({
  authServiceClient: { sessionLoginVerified: mocks.sessionLoginVerified },
}));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: {
    span: (_name: string, run: (span: unknown) => unknown) =>
      run({
        setAttr: (key: string, value: unknown) => mocks.attrs.set(key, value),
      }),
  },
}));

const { exchangeAppSignupCode, sendEmailCode } = await import(
  './auth-requests'
);

const HANDOFF_ID = '01938f2e-7c4a-7b3e-9a51-2f6d8c0e4b17';

describe('an email that signs in through its organization', () => {
  const location = window.location;
  let assigned: string | undefined;

  beforeEach(() => {
    vi.clearAllMocks();
    assigned = undefined;
    const page = new URL('https://www.macro.com/app/signup');
    Object.defineProperty(window, 'location', {
      configurable: true,
      value: {
        origin: page.origin,
        get href() {
          return page.href;
        },
        set href(url: string) {
          assigned = url;
        },
      },
    });
    mocks.platformFetch.mockResolvedValue(
      new Response(JSON.stringify({ idp_id: 'idp' }), { status: 202 })
    );
  });
  afterEach(() => {
    Object.defineProperty(window, 'location', {
      configurable: true,
      value: location,
    });
  });

  const send = () =>
    sendEmailCode({ email: 'member@example.com', isAgent: false });

  it('returns to this page with the login hint left, as SSO buttons do', async () => {
    expect(await send()).toEqual({ t: 'redirected' });

    const sso = new URL(assigned ?? '');
    expect(sso.pathname).toBe('/login/sso');
    expect(sso.searchParams.get('idp_id')).toBe('idp');
    expect(sso.searchParams.get('original_url')).toBe(
      'https://www.macro.com/app/signup'
    );
    expect(mocks.syncLoginStorage).toHaveBeenCalledWith(true);
  });

  it.each(['ios', 'android', 'desktop'])(
    'leaves the %s app on its own callback',
    async (platform) => {
      mocks.platform.current = platform;
      try {
        expect(await send()).toEqual({ t: 'redirected' });
      } finally {
        mocks.platform.current = 'web';
      }

      const sso = new URL(assigned ?? '');
      expect(sso.searchParams.has('original_url')).toBe(false);
      expect(mocks.syncLoginStorage).not.toHaveBeenCalled();
    }
  );
});

describe('exchangeAppSignupCode', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.attrs.clear();
    vi.spyOn(console, 'error').mockImplementation(() => {});
  });

  it('redeems with the verifier', async () => {
    mocks.sessionLoginVerified.mockResolvedValueOnce(ok({}));
    expect(
      await exchangeAppSignupCode({
        token: 'code',
        handoffId: HANDOFF_ID,
        verifier: 'a'.repeat(43),
      })
    ).toBe(true);
    expect(mocks.sessionLoginVerified).toHaveBeenCalledWith({
      sessionCode: 'code',
      verifier: 'a'.repeat(43),
    });
    expect(mocks.attrs.get('auth.app_handoff.outcome')).toBe('redeemed');
  });

  it('traces a code that came back without a verifier to redeem it', async () => {
    expect(
      await exchangeAppSignupCode({
        token: 'code',
        handoffId: HANDOFF_ID,
        verifier: undefined,
      })
    ).toBe(false);
    expect(mocks.sessionLoginVerified).not.toHaveBeenCalled();
    expect(mocks.attrs.get('auth.app_handoff.id')).toBe(HANDOFF_ID);
    expect(mocks.attrs.get('auth.app_handoff.outcome')).toBe(
      'missing_verifier'
    );
  });
});
