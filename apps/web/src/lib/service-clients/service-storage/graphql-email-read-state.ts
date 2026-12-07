import {
  executeOptimisticMutation,
  optimisticMutationDispositionOf,
  type QueryRevalidation,
} from '@graphql-cache/exchange/optimistic';
import type { AnyVariables, Client, OperationResult } from '@urql/core';
import {
  MarkEmailThreadSeenDocument,
  MarkEmailThreadSeenWithMessagesDocument,
  MarkEmailThreadUnreadDocument,
} from './graphql/generated/graphql';

export type EmailReadStateDisposition = 'committed' | 'queued';

function readStateDisposition<T, V extends AnyVariables>(
  result: OperationResult<T, V>,
  hasReadState: boolean
): EmailReadStateDisposition {
  const disposition = optimisticMutationDispositionOf(result);
  if (disposition?.kind === 'queued') return 'queued';
  if (disposition?.kind === 'permanently-failed') throw disposition.error;
  if (result.error) throw result.error;
  if (disposition?.kind === 'committed') return 'committed';
  if (!hasReadState)
    throw new Error('Email read-state mutation returned no data');
  return 'committed';
}

/** The cache exchange owns optimistic commit/rollback, including offline replay.
 * `withMessages` brings back the thread's message read flags too. */
export async function markGraphqlEmailThreadSeen(
  client: Client,
  threadId: string,
  revalidations: readonly QueryRevalidation[] = [],
  withMessages = false,
  shownUnreadMessageIds: readonly string[] = []
): Promise<EmailReadStateDisposition> {
  const variables = { input: { threadId } };
  // A detail view has already shown these messages as unread. Install the
  // read flags durably before sending the write so a reload can see them
  // even if it interrupts the response.
  const mutation = shownUnreadMessageIds.length
    ? executeOptimisticMutation(
        client,
        MarkEmailThreadSeenWithMessagesDocument,
        variables,
        {
          markEmailThreadSeen: {
            __typename: 'GraphqlSoupEmailThread',
            id: threadId,
            isRead: true,
            messages: shownUnreadMessageIds.map((id) => ({
              __typename: 'GraphqlSoupEmailMessage' as const,
              id,
              isRead: true,
            })),
          },
        },
        { uuid: crypto.randomUUID(), revalidations }
      )
    : client.mutation(
        withMessages
          ? MarkEmailThreadSeenWithMessagesDocument
          : MarkEmailThreadSeenDocument,
        variables,
        { optimisticMutation: { revalidations } }
      );
  const result = await mutation.toPromise();
  return readStateDisposition(
    result,
    Boolean(result.data?.markEmailThreadSeen)
  );
}

/** Resolve the inbox's UNREAD label server-side so optimism never waits on labels. */
export async function markGraphqlEmailThreadUnread(
  client: Client,
  threadId: string,
  revalidations: readonly QueryRevalidation[] = [],
  uuid?: string
): Promise<EmailReadStateDisposition> {
  const result = await client
    .mutation(
      MarkEmailThreadUnreadDocument,
      { input: { threadId } },
      { optimisticMutation: { revalidations, uuid } }
    )
    .toPromise();
  return readStateDisposition(
    result,
    Boolean(result.data?.markEmailThreadUnread)
  );
}
