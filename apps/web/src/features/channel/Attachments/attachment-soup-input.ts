import {
  defineQueryFilters,
  type Query,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { stringToItemType } from '@service-storage/client';
import type { ApiChannelAttachment } from '@service-storage/generated/schemas/apiChannelAttachment';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';

/**
 * Scope a Soup list to exactly the attachment entities. `defineQueryFilters`
 * NIL-fills every entity type we don't reference, so Soup never fans out to
 * CRM companies or foreign entities (which it would otherwise fetch unfiltered).
 */
export function attachmentSoupInput(
  attachments: readonly ApiChannelAttachment[]
): SoupInitialInput {
  const documentId: string[] = [];
  const threadId: string[] = [];
  const chatId: string[] = [];
  const channelId: string[] = [];
  const folderId: string[] = [];
  const callId: string[] = [];

  for (const a of attachments) {
    switch (stringToItemType(a.entity_type)) {
      case 'document':
        documentId.push(a.entity_id);
        break;
      case 'email':
        threadId.push(a.entity_id);
        break;
      case 'chat':
        chatId.push(a.entity_id);
        break;
      case 'channel':
        channelId.push(a.entity_id);
        break;
      case 'project':
        folderId.push(a.entity_id);
        break;
      case 'call':
        callId.push(a.entity_id);
        break;
    }
  }

  const include: NonNullable<Query['include']> = {};
  if (documentId.length) include.documentId = documentId;
  if (threadId.length) include.threadId = threadId;
  if (chatId.length) include.chatId = chatId;
  if (channelId.length) include.channelId = channelId;
  if (folderId.length) include.folderId = folderId;
  if (callId.length) include.callId = callId;

  return soupInputFromQuery(defineQueryFilters({ include }), { limit: 500 })
    .initial;
}
