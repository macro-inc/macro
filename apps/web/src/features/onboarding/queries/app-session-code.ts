import { Telemetry } from '@macro-inc/observability';
import { authServiceClient } from '@service-auth/client';
import type { AppHandoff } from '../core/app-handoff';

/**
 * Mints the session code that signs the native app in. The span records the
 * handoff id, which the app's own spans carry too, and never the code or the
 * challenge. An answer without a code (an auth service that predates bound
 * codes answers `{}`) is a failure, not a mint.
 */
export function mintAppSessionCode(
  handoff: AppHandoff
): Promise<string | undefined> {
  return Telemetry.span('auth.app_handoff.mint', async (span) => {
    span.setAttr('auth.app_handoff.id', handoff.handoffId);
    const result = await authServiceClient.sessionCreation({
      challenge: handoff.challenge,
    });
    const code = result.isOk() ? result.value.sessionCode : undefined;
    const minted = typeof code === 'string' && code.length > 0;
    span.setAttr(
      'auth.app_handoff.outcome',
      minted ? 'minted' : result.isOk() ? 'no_code' : 'failed'
    );
    if (result.isErr())
      console.error('Failed to mint the app session code', result.error);
    else if (!minted)
      console.error('The auth service answered without a session code');
    return minted ? code : undefined;
  });
}
