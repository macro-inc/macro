import { createQueryKeys } from '@lukemorales/query-key-factory';
import type { PreviewViewStandardLabel } from '@service-email/generated/schemas';

export const emailKeys = createQueryKeys('email', {
  all: null,
  draftReplySettings: (userId: string | undefined) => ({ queryKey: [userId] }),
  draftReplyOrigins: (threadId: string) => ({ queryKey: [threadId] }),
  settingsOperations: (linkId: string) => ({ queryKey: [linkId] }),
  imapSettings: (userId: string | undefined, linkId: string) => ({
    queryKey: [userId, linkId],
  }),
  threadOperations: (threadId: string) => ({ queryKey: [threadId] }),
  messageOperation: (messageId: string) => ({ queryKey: [messageId] }),
  labels: null,
  links: (userId: string | undefined) => ({ queryKey: [userId] }),
  inboxSuggestion: (
    userId: string | undefined,
    session: number | undefined
  ) => ({ queryKey: [userId, session] }),
  linksHealthProbe: (userId: string | undefined) => ({ queryKey: [userId] }),
  recipientScores: (userId: string | undefined, inboxScopeKey?: string) => ({
    queryKey: inboxScopeKey === undefined ? [userId] : [userId, inboxScopeKey],
  }),
  correspondents: (
    userId: string | undefined,
    operator: 'from' | 'to',
    query: string
  ) => ({
    queryKey: [userId, operator, query],
  }),
  threads: null,
  thread: (threadId: string) => ({
    queryKey: [threadId],
  }),
  threadReadReceipts: (userId: string | undefined, threadId: string) => ({
    queryKey: [userId, threadId],
  }),
  messageReadReceiptEvents: (
    userId: string | undefined,
    threadId: string,
    messageId: string
  ) => ({
    queryKey: [userId, threadId, messageId],
  }),
  recentReadReceipts: (userId: string | undefined, linkIds: string[]) => ({
    queryKey: [userId, { linkIds }],
  }),
  messageInbox: (messageId: string | undefined) => ({
    queryKey: ['message-inbox', messageId],
  }),
  composeDraftState: (params: {
    draftId: string;
    threadId: string;
    inboxId?: string;
  }) => ({
    queryKey: ['compose-draft-state', params],
  }),
  scheduledMessages: (linkIds: string[]) => ({
    queryKey: [{ linkIds }],
  }),
  previews: (params: {
    view: PreviewViewStandardLabel;
    limit?: number;
    sort_method?: string;
  }) => ({
    queryKey: [{ infinite: true, ...params }],
  }),
});
