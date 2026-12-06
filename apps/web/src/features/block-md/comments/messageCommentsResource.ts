import { useUserId } from '@core/context/user';
import { useMessageActions } from '@queries/messages/document-messages';
import { useSendMessageMutation } from '@queries/messages/mutations';
import type { PostMessage } from '@service-storage/messages';
import { useMarkdownDocument } from '../context/markdown-document-context';

function useDocumentMessageActions() {
  const { documentId } = useMarkdownDocument();
  return useMessageActions(() => ({
    type: 'document',
    id: documentId(),
  }));
}

export function useCreateMarkedMessageResource() {
  const messages = useDocumentMessageActions();
  return (
    content: string,
    markId: string,
    markedText: string | undefined,
    mentions?: PostMessage['mentions'],
    attachments?: PostMessage['attachments']
  ) =>
    messages.post({
      content,
      // The server trims and bounds the snapshot; it is sent as the mark reads.
      anchor: { type: 'markdown', mark_id: markId, marked_text: markedText },
      mentions,
      attachments,
    });
}

/**
 * Posts the root of a discussion on a whole block. `rootId` is the id the
 * draft was keyed by, so the posted discussion replaces the draft in place.
 */
export function useCreateBlockMessageResource() {
  const { documentId } = useMarkdownDocument();
  const userId = useUserId();
  const send = useSendMessageMutation();
  return (
    block: { blockId: string; blockType?: string; rootId: string },
    content: string,
    mentions?: PostMessage['mentions'],
    attachments?: PostMessage['attachments']
  ) => {
    const senderId = userId();
    if (!senderId) throw new Error('Sign in to comment');
    return send.mutateAsync({
      parent: { type: 'document', id: documentId() },
      message: {
        content,
        anchor: {
          type: 'markdown_block',
          block_id: block.blockId,
          block_type: block.blockType,
        },
        mentions,
        attachments,
      },
      senderId,
      optimisticId: block.rootId,
    });
  };
}

export function useCreateMessageReplyResource() {
  return useDocumentMessageActions().post;
}
