import {
  appendMetaClickIds,
  metaClickHeaders,
} from '@app/lib/analytics/metaClickIds';
import { SERVER_HOSTS } from '@core/constant/servers';
import { syncLoginStorage } from '@core/util/cookies';
import { isPlatform } from '@core/util/platform';
import { platformFetch } from '@core/util/platformFetch';
import { Telemetry } from '@macro-inc/observability';
import { authServiceClient } from '@service-auth/client';
import type { SendCodeResult, VerifyCodeResult } from '../context/auth-context';

/** Where the passwordless magic link returns. */
const REDIRECT_URI = `${window.location.origin}/app`;

/** The one account that signs in with a password instead of a code. */
const PASSWORD_LOGIN_EMAIL_SHA256 =
  '0d10222b5594dbb0eb5d2bccbc9b5d8e9ff83e99421b573fb32c8a7b74491c81';

async function isPasswordLogin(email: string) {
  const digest = await crypto.subtle.digest(
    'SHA-256',
    new TextEncoder().encode(email.toLowerCase())
  );
  const hex = Array.from(new Uint8Array(digest))
    .map((byte) => byte.toString(16).padStart(2, '0'))
    .join('');
  return hex === PASSWORD_LOGIN_EMAIL_SHA256;
}

const referralCode = () =>
  new URL(window.location.href).searchParams.get('referral_code');

/** Starts passwordless sign-in, or signs in a password account directly. */
export async function sendEmailCode(input: {
  email: string;
  password?: string;
  isAgent: boolean;
}): Promise<SendCodeResult> {
  const { email, password, isAgent } = input;
  if (await isPasswordLogin(email)) {
    if (!password) return { t: 'password-required' };
    const tokens = await authServiceClient.passwordLogin({ password, email });
    return tokens.isErr()
      ? {
          t: 'failed',
          message:
            'Failed to login. Check your email and password then try again.',
        }
      : { t: 'signed-in' };
  }

  const referral_code = referralCode();
  const response = await platformFetch(
    `${SERVER_HOSTS['auth-service']}/login/passwordless`,
    {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        ...metaClickHeaders(),
      },
      body: JSON.stringify({
        redirect_uri: REDIRECT_URI,
        email,
        ...(referral_code && { referral_code }),
        ...(isAgent && { is_agent: true }),
      }),
    }
  ).catch(() => undefined);
  if (!response) return { t: 'failed', message: 'Unable to reach Macro.' };
  if (!response.ok) return { t: 'failed', message: await response.text() };

  // 202: the address must sign in through its organization's identity provider.
  if (response.status === 202) {
    const body: unknown = await response.json().catch(() => undefined);
    if (
      !body ||
      typeof body !== 'object' ||
      !('idp_id' in body) ||
      typeof body.idp_id !== 'string' ||
      !body.idp_id
    )
      return {
        t: 'failed',
        message: 'Unable to start SSO login for this email.',
      };
    const sso = new URL(`${SERVER_HOSTS['auth-service']}/login/sso`);
    sso.searchParams.set('idp_id', body.idp_id);
    sso.searchParams.set('login_hint', email);
    if (referral_code) sso.searchParams.set('referral_code', referral_code);
    appendMetaClickIds(sso);
    if (isPlatform('web')) {
      // Return to this page, as the Google and Microsoft buttons do, not to
      // the default `macro.com/app`: another origin loses this tab's state
      // (a sign-up the native app is waiting on), and the native apps claim
      // that link. The callback sets only HttpOnly cookies, so leave the
      // login hint now or the return load shows sign-in again.
      sso.searchParams.set('original_url', window.location.href);
      syncLoginStorage(true);
    }
    window.location.href = sso.toString();
    return { t: 'redirected' };
  }

  // Local backends return the code so seeded persona logins skip the inbox.
  if (import.meta.env.DEV) {
    const body = (await response.json().catch(() => undefined)) as
      | { code?: string }
      | undefined;
    if (body?.code) return { t: 'code-sent', autoCode: body.code };
  }
  return { t: 'code-sent' };
}

export async function verifyEmailCode(input: {
  email: string;
  code: string;
}): Promise<VerifyCodeResult> {
  const result = await authServiceClient.passwordlessCallback(input);
  if (result.isOk()) return { t: 'verified' };
  const code = result.error[0]?.code;
  if (code === 'UNAUTHORIZED') return { t: 'invalid-code' };
  if (code === 'RATE_LIMITED') return { t: 'rate-limited' };
  return { t: 'failed' };
}

/** Exchanges the session code an SSO return carries for session cookies. */
export async function exchangeSessionCode(token: string): Promise<boolean> {
  const result = await authServiceClient.sessionLogin({ session_code: token });
  if (result.isErr())
    console.error('Failed to redeem session code', result.error);
  return result.isOk();
}

/**
 * Redeems the session code a browser sign-up handed back to the app, with
 * the verifier the app kept for it. Without one (another install, or the
 * sign-up expired or was finished) the code cannot sign in, and the span
 * says so. The span carries the handoff id the browser's spans carry, never
 * the code or the verifier.
 */
export function exchangeAppSignupCode(input: {
  token: string;
  handoffId: string;
  verifier: string | undefined;
}): Promise<boolean> {
  return Telemetry.span('auth.app_handoff.redeem', async (span) => {
    span.setAttr('auth.app_handoff.id', input.handoffId);
    if (input.verifier === undefined) {
      span.setAttr('auth.app_handoff.outcome', 'missing_verifier');
      console.error('No verifier for the app sign-up code');
      return false;
    }
    const result = await authServiceClient.sessionLoginVerified({
      sessionCode: input.token,
      verifier: input.verifier,
    });
    span.setAttr(
      'auth.app_handoff.outcome',
      result.isOk() ? 'redeemed' : 'failed'
    );
    if (result.isErr())
      console.error('Failed to redeem the app sign-up code', result.error);
    return result.isOk();
  });
}
