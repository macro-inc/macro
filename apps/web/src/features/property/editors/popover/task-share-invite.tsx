import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useDocumentShareModal } from '@core/component/TopBar/shareModal';
import { emailToId, recipientEntityMapper } from '@core/user';
import {
  useDocumentAccessLevelQuery,
  useDocumentMetadataQuery,
} from '@queries/storage/document-metadata';
import { createEffect, on, onMount } from 'solid-js';

/**
 * Opens a task's Share with an address that has no Macro account as its
 * recipient, so sending invites them as Share does, and reports when it
 * closes. Rendered beside the picker, since the picker closes first.
 */
export function TaskShareInvite(props: {
  taskId: string;
  email: string;
  onClose: () => void;
}) {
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
    }),
    { onClose: props.onClose }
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
        props.onClose();
      }
    )
  );
  return null;
}
