import { okAsync } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  appSignupVerifier: vi.fn(),
  finishAppSignups: vi.fn(),
  exchangeAppSignupCode: vi.fn(),
  exchangeSessionCode: vi.fn(),
  syncLoginStorage: vi.fn(),
  unsetTokenPromise: vi.fn(),
  invalidateAllAfterLogin: vi.fn(async () => {}),
}));

vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({}),
}));
vi.mock('@core/component/Toast/Toast', () => ({ toast: {} }));
vi.mock('@core/email-link', () => ({
  useEmailLinks: () => ({ initEmailLink: () => okAsync(undefined) }),
}));
vi.mock('@core/util/cookies', () => ({
  syncLoginStorage: mocks.syncLoginStorage,
}));
vi.mock('@core/context/user', () => ({ deriveIsAuthenticated: () => false }));
vi.mock('@queries/gate', () => ({ queryReadyGate: () => false }));
vi.mock('@core/util/fetchWithToken', () => ({
  unsetTokenPromise: mocks.unsetTokenPromise,
}));
vi.mock('@queries/auth/user-info', () => ({
  invalidateAllAfterLogin: mocks.invalidateAllAfterLogin,
  useUserInfoQuery: () => ({}),
}));
vi.mock('./useSsoLogin', () => ({ useSsoLogin: () => vi.fn() }));
vi.mock('./primitives/app-signup', () => ({
  appSignupVerifier: mocks.appSignupVerifier,
  finishAppSignups: mocks.finishAppSignups,
  startAppSignup: vi.fn(),
}));
vi.mock('./queries/auth-requests', () => ({
  exchangeAppSignupCode: mocks.exchangeAppSignupCode,
  exchangeSessionCode: mocks.exchangeSessionCode,
  sendEmailCode: vi.fn(),
  verifyEmailCode: vi.fn(),
}));

const { createAppAuthContext } = await import('./create-app-auth-context');

const HANDOFF_ID = '01938f2e-7c4a-7b3e-9a51-2f6d8c0e4b17';
const VERIFIER = 'a'.repeat(43);

describe('redeemSessionToken', () => {
  beforeEach(() => vi.clearAllMocks());

  it('redeems a handed-back code with the verifier of its sign-up', async () => {
    mocks.appSignupVerifier.mockReturnValue(VERIFIER);
    mocks.exchangeAppSignupCode.mockResolvedValue(true);

    expect(
      await createAppAuthContext().redeemSessionToken('code', HANDOFF_ID)
    ).toBe(true);

    expect(mocks.appSignupVerifier).toHaveBeenCalledWith(HANDOFF_ID);
    expect(mocks.exchangeAppSignupCode).toHaveBeenCalledWith({
      token: 'code',
      handoffId: HANDOFF_ID,
      verifier: VERIFIER,
    });
    expect(mocks.exchangeSessionCode).not.toHaveBeenCalled();
    expect(mocks.syncLoginStorage).toHaveBeenCalledWith(true);
    expect(mocks.finishAppSignups).toHaveBeenCalledOnce();
    expect(mocks.invalidateAllAfterLogin).toHaveBeenCalledOnce();
  });

  it('never falls back to a plain redemption without the verifier', async () => {
    mocks.appSignupVerifier.mockReturnValue(undefined);
    mocks.exchangeAppSignupCode.mockResolvedValue(false);

    expect(
      await createAppAuthContext().redeemSessionToken('code', HANDOFF_ID)
    ).toBe(false);

    // Still asked, so the redemption's span records the missing verifier.
    expect(mocks.exchangeAppSignupCode).toHaveBeenCalledWith({
      token: 'code',
      handoffId: HANDOFF_ID,
      verifier: undefined,
    });
    expect(mocks.exchangeSessionCode).not.toHaveBeenCalled();
    expect(mocks.syncLoginStorage).not.toHaveBeenCalled();
    expect(mocks.finishAppSignups).not.toHaveBeenCalled();
    expect(mocks.invalidateAllAfterLogin).not.toHaveBeenCalled();
  });

  it('redeems a code without a handoff as a plain one', async () => {
    mocks.exchangeSessionCode.mockResolvedValue(true);

    expect(await createAppAuthContext().redeemSessionToken('code')).toBe(true);

    expect(mocks.exchangeSessionCode).toHaveBeenCalledWith('code');
    expect(mocks.exchangeAppSignupCode).not.toHaveBeenCalled();
  });
});

describe('completeLogin', () => {
  beforeEach(() => vi.clearAllMocks());

  it('ends the sign-ups this app sent to the browser', async () => {
    await createAppAuthContext().completeLogin();

    expect(mocks.finishAppSignups).toHaveBeenCalledOnce();
    expect(mocks.unsetTokenPromise).toHaveBeenCalledOnce();
  });
});
