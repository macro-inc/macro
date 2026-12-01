import { useDocumentShareModal } from '@core/component/TopBar/shareModal';
import { emailToId, recipientEntityMapper } from '@core/user';
import { onMount } from 'solid-js';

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
  return null;
}
