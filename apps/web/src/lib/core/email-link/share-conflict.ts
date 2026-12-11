import { createSignal } from 'solid-js';

export type ShareInboxConflictRequest = {
  emailAddress: string;
  ownerEmail: string;
  onShare: () => void;
};

/**
 * Pending shared-inbox confirmation, asked over the app: by the native
 * add-inbox flow, and by the `/inbox-link-callback` route after it has handed
 * off to the layout the person left, like its other outcomes.
 */
const [shareInboxConflict, setShareInboxConflict] =
  createSignal<ShareInboxConflictRequest | null>(null);

export { shareInboxConflict };

export const requestShareInboxConfirmation = (
  request: ShareInboxConflictRequest
) => setShareInboxConflict(request);

export const dismissShareInboxConfirmation = () => setShareInboxConflict(null);
