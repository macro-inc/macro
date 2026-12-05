import {
  channelMessagePreview,
  messageAttachmentKinds,
} from '@app/features/notifications/notification-metadata';
import { getBotDisplayName } from '@queries/messages/message-sender';
import { isChannelPreviewItem, type PreviewItem } from '@queries/preview';
import type { MessageContext } from '@queries/preview/types';

/**
 * What a list row shows for a channel message, from the preview of its
 * channel loaded at that message (`previewEntity`). Until the channel loads,
 * and for a viewer who cannot open it, nothing of the message shows.
 */
export type MessageRow =
  | { state: 'loading' }
  | { state: 'no_access' }
  | { state: 'deleted' }
  | {
      state: 'ready';
      channelName: string;
      /** Absent until the message itself loads, or when it cannot. */
      message?: {
        author: string;
        createdAt: string;
        /** Markdown of the message's own words, or "Sent an attachment". */
        snippet: string;
        /** The thread it replies in; absent for a thread's root. */
        threadId?: string;
      };
    };

/** Who wrote the message, as its channel names them. */
function messageAuthor(
  message: MessageContext,
  userName: (senderId: string) => string
): string {
  if (message.guest_name) return `${message.guest_name} (Guest)`;
  const imported = message.imported_author?.name?.trim();
  if (imported) return imported;
  return (
    getBotDisplayName(message.sender_id, message.sender) ??
    userName(message.sender_id)
  );
}

export function messageRow(
  preview: PreviewItem,
  messageId: string,
  userName: (senderId: string) => string
): MessageRow {
  if (preview.loading) return { state: 'loading' };
  if (preview.access === 'no_access') return { state: 'no_access' };
  if (preview.access === 'does_not_exist') return { state: 'deleted' };
  // A channel preview is the only kind a message row loads.
  if (!isChannelPreviewItem(preview)) return { state: 'loading' };
  const message = preview.messageContext;
  if (message?.deleted_at) return { state: 'deleted' };
  return {
    state: 'ready',
    channelName: preview.name,
    message: message && {
      author: messageAuthor(message, userName),
      createdAt: message.created_at,
      snippet: channelMessagePreview({
        messageContent: message.content,
        hasAttachments: message.attachments.length > 0,
        attachmentKinds: messageAttachmentKinds(message.attachments),
      }),
      threadId:
        message.thread_id && message.thread_id !== messageId
          ? message.thread_id
          : undefined,
    },
  };
}
