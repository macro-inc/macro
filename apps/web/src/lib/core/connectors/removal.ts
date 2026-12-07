import { toast } from '@core/component/Toast/Toast';
import type { RemovedConnector } from '@service-cognition/generated/schemas/removedConnector';

/** What a removal's message says for each thing that became of the grant. */
export type RemovalWords = Record<RemovedConnector['revocation'], string>;

/** The English for a removal of the connection to `app`. */
export function englishRemovalWords(app: string): RemovalWords {
  return {
    revoked: `Access revoked at ${app}`,
    notRevocable: `Macro deleted its copy; revoke access in ${app}'s settings`,
    failed: `Couldn't revoke at ${app}; revoke it there`,
  };
}

/**
 * What to tell the user after removing a connection: deleting Macro's copy
 * never revokes the app's access on its own (CS-72), so the message says
 * whether the app's access ended or must be revoked there.
 */
export function removalNotice(
  removed: RemovedConnector,
  words: RemovalWords
): { tone: 'success' | 'alert'; message: string } {
  // A revocation this build doesn't know reads as one it couldn't confirm.
  const message = words[removed.revocation] ?? words.notRevocable;
  return {
    tone: removed.revocation === 'revoked' ? 'success' : 'alert',
    message,
  };
}

/** {@link announceRemoval} for `app`, to hand a removal as its `announce`. */
export function announceTo(
  app: string,
  words?: RemovalWords
): (removed: RemovedConnector) => void {
  return (removed) => announceRemoval(app, removed, words);
}

/** Toast {@link removalNotice} for a finished removal of `app`. */
export function announceRemoval(
  app: string,
  removed: RemovedConnector,
  words: RemovalWords = englishRemovalWords(app)
): void {
  const notice = removalNotice(removed, words);
  if (notice.tone === 'success') toast.success(notice.message);
  else toast.alert(notice.message);
}
