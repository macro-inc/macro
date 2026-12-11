import { t } from '@app/lib/i18n';
import {
  useCloseParentHoverCard,
  useIsInsideHoverCard,
} from '@core/component/HoverCard';
import { toast } from '@core/component/Toast/Toast';
import { useDocumentShareModal } from '@core/component/TopBar/shareModal';
import { emailToId, recipientEntityMapper } from '@core/user';
import type { Span } from '@macro-inc/observability';
import {
  useDocumentAccessLevelQuery,
  useDocumentMetadataQuery,
} from '@queries/storage/document-metadata';
import { createEffect, on, onMount } from 'solid-js';
import { reachedInvitee } from './invitee';

/**
 * Opens a task's Share with an address that has no Macro account as its
 * recipient, so sending invites them as Share does, and reports when Share
 * reached them and when the invite is over: Share has closed (or opened, in
 * a hover card), or can't open. Rendered beside the picker, since the picker
 * closes first.
 */
export function TaskShareInvite(props: {
  taskId: string;
  email: string;
  /** Share's direct messages reached the address, which is then assigned
   * under Share's span. Called even after a hover card's Share outlives this
   * invite. */
  onInvited: (span: Span) => void;
  onDone: () => void;
  /** Returns focus to the picker's pill once Share closes. */
  returnFocus: () => void;
}) {
  // A hover card is drawn above dialogs, so inside one Share opens on its
  // own and the card closes as it opens. Elsewhere Share stays with the
  // picker, inside the task's block when it is open, so sending refreshes
  // that block's sharing state, and gives focus back to the pill as it
  // closes: Share can open before the picker has returned it.
  const closeHoverCard = useCloseParentHoverCard();
  const openShare = useDocumentShareModal(
    () => ({
      documentId: props.taskId,
      blockAlias: 'task',
      initialRecipients: [
        recipientEntityMapper('custom')({
          id: emailToId(props.email),
          email: props.email,
          invalid: false,
        }),
      ],
      onDelivered: (userIds, span) => {
        if (reachedInvitee(userIds, props.email)) props.onInvited(span);
      },
    }),
    useIsInsideHoverCard()
      ? {
          detached: true,
          onOpen: () => {
            props.onDone();
            closeHoverCard();
          },
        }
      : {
          onClose: () => {
            props.returnFocus();
            props.onDone();
          },
        }
  );
  onMount(openShare);

  // Share opens only once the task's details and access have loaded, so a
  // read that fails ends the invite instead of leaving it waiting.
  const metadata = useDocumentMetadataQuery(() => props.taskId);
  const accessLevel = useDocumentAccessLevelQuery(() => props.taskId);
  createEffect(
    on(
      () => metadata.isLoadingError || accessLevel.isLoadingError,
      (failed) => {
        if (!failed) return;
        toast.failure(t('viewMenus.inviteFailed', { email: props.email }));
        props.onDone();
      }
    )
  );
  return null;
}
