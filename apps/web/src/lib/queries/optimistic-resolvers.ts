import { optimisticResolver } from '@graphql-cache/exchange/optimistic-resolvers';
import {
  MarkEmailThreadSeenDocument,
  MarkEmailThreadUnreadDocument,
  SetEmailThreadArchivedDocument,
  SetEmailThreadFolderStatesDocument,
  SetEmailThreadsArchivedDocument,
  UpdateNotificationsDocument,
} from '../service-clients/service-storage/graphql/generated/graphql';
import { entityOptimisticResolvers } from './entity-optimistic-resolvers';
import { propertyCatalogOptimisticResolvers } from './properties/catalog/resolvers';

/** Local mutation semantics. Only predicted fields enter the optimistic layer. */
export const soupOptimisticResolvers = [
  ...entityOptimisticResolvers,
  ...propertyCatalogOptimisticResolvers,
  // Also answers the mark that brings back message read flags. Those wait
  // for the server: predicting them would fold the unread mail of the thread
  // a row is opening before the reader sees it.
  optimisticResolver(MarkEmailThreadSeenDocument, ({ input }) => ({
    __typename: 'GraphqlSoupEmailThread',
    id: String(input.threadId),
    isRead: true,
  })),
  optimisticResolver(MarkEmailThreadUnreadDocument, ({ input }) => ({
    __typename: 'GraphqlSoupEmailThread',
    id: String(input.threadId),
    isRead: false,
  })),
  optimisticResolver(SetEmailThreadArchivedDocument, ({ input }) => ({
    __typename: 'GraphqlSoupEmailThread',
    id: String(input.threadId),
    inboxVisible: !input.archived,
  })),
  optimisticResolver(SetEmailThreadFolderStatesDocument, ({ input }) =>
    input.threadIds.map((threadId) => {
      const thread = {
        __typename: 'GraphqlSoupEmailThread' as const,
        id: String(threadId),
      };
      return {
        threadId: thread.id,
        error: null,
        effect:
          input.field === 'TRASHED' && input.value
            ? {
                ...thread,
                inboxVisible: false,
                mailAllPreview: null,
                mailDraftPreview: null,
                mailSentPreview: null,
              }
            : thread,
      };
    })
  ),
  // Which threads fail is the server's call; it reloads them with their
  // unchanged state.
  optimisticResolver(SetEmailThreadsArchivedDocument, ({ input }) => ({
    threads: input.threadIds.map((id) => ({
      __typename: 'GraphqlSoupEmailThread' as const,
      id: String(id),
      inboxVisible: !input.archived,
    })),
  })),
  optimisticResolver(UpdateNotificationsDocument, ({ input }) =>
    input.notificationIds.map((id) => ({
      __typename: 'GraphqlNotification',
      id: String(id),
      // Seen/reopen are conditional transitions; don't invent their outcomes.
      ...(input.operation === 'MARK_DONE' ? { state: 'DONE' as const } : {}),
    }))
  ),
];
