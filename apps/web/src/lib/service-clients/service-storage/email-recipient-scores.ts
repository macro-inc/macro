import { CombinedError } from '@urql/core';
import {
  EmailRecipientScoresDocument,
  type EmailRecipientScoresQuery,
} from './graphql/generated/graphql';
import { getGraphqlSoupNetworkClient } from './graphql-soup';

export type EmailRecipientScoreRow =
  EmailRecipientScoresQuery['user']['emailRecipientScores'][number];

const DEFAULT_LIMIT = 500;

/** Whether the GraphQL error means the deployed backend schema does not yet
 * expose `emailRecipientScores` (web build shipped ahead of DSS). */
export function isMissingEmailRecipientScoresField(error: unknown): boolean {
  if (!(error instanceof CombinedError)) return false;
  return error.graphQLErrors.some(
    (entry) =>
      entry.message.includes('Unknown field') &&
      entry.message.includes('emailRecipientScores')
  );
}

/** Bounded sent-mail correspondence scores across the viewer's owned and
 * delegated inboxes. Returns an empty list gracefully when talking to an
 * older backend that does not yet serve the field. */
export async function fetchEmailRecipientScores(
  signal?: AbortSignal,
  limit = DEFAULT_LIMIT
): Promise<EmailRecipientScoresQuery['user']> {
  signal?.throwIfAborted();
  const result = await getGraphqlSoupNetworkClient()
    .query(
      EmailRecipientScoresDocument,
      { limit },
      {
        requestPolicy: 'network-only',
        fetchOptions: signal ? { signal } : undefined,
      }
    )
    .toPromise();
  signal?.throwIfAborted();
  if (result.error) {
    if (isMissingEmailRecipientScoresField(result.error)) {
      return { id: '', emailRecipientScores: [] };
    }
    throw result.error;
  }
  if (!result.data) {
    throw new Error('Email recipient scores returned no data');
  }
  return result.data.user;
}
