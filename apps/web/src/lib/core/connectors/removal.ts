import { toast } from '@core/component/Toast/Toast';
import type { RemovedConnector } from '@service-cognition/generated/schemas/removedConnector';
import { match } from 'ts-pattern';

/**
 * What to tell the user after removing their connection to `app`: deleting
 * Macro's copy never revokes the app's access on its own (CS-72), so the
 * message says whether the app's access ended or must be revoked there.
 */
export function removalNotice(
  app: string,
  removed: RemovedConnector
): { tone: 'success' | 'alert'; message: string } {
  return match(removed.revocation)
    .with('revoked', () => ({
      tone: 'success' as const,
      message: `Access revoked at ${app}`,
    }))
    .with('notRevocable', () => ({
      tone: 'alert' as const,
      message: `Macro deleted its copy; revoke access in ${app}'s settings`,
    }))
    .with('failed', () => ({
      tone: 'alert' as const,
      message: `Couldn't revoke at ${app}; revoke it there`,
    }))
    .exhaustive(() => ({
      tone: 'alert' as const,
      message: `Macro deleted its copy; check ${app}'s settings`,
    }));
}

/** Toast {@link removalNotice} for a finished removal. */
export function announceRemoval(app: string, removed: RemovedConnector): void {
  const notice = removalNotice(app, removed);
  if (notice.tone === 'success') toast.success(notice.message);
  else toast.alert(notice.message);
}
