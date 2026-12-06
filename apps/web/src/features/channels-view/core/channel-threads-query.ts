import {
  clause,
  compileGraphqlClause,
  confine,
  graphqlFiltersFromFacetTrees,
} from '@app/features/soup/filters';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';

const CHANNEL_THREADS_PAGE_SIZE = 20;

/**
 * Threads the user takes part in, most recent reply first, except messages
 * they sent that nobody has answered. With a channel id, only that
 * conversation's threads; without one, across every conversation.
 */
export function channelThreadsSoupInput(
  userId: string,
  channelId: string | undefined,
  limit = CHANNEL_THREADS_PAGE_SIZE
): SoupInitialInput {
  const involved = clause.and(
    clause.eq('channelThreadParticipantId', userId),
    clause.not(
      clause.and(
        clause.eq('channelThreadRootSenderId', userId),
        clause.eq('channelThreadHasReplies', false)
      )
    )
  );
  return {
    limit,
    expand: true,
    sortMethod: 'UPDATED_AT',
    filters: graphqlFiltersFromFacetTrees(
      compileGraphqlClause(
        confine({
          cthf: channelId
            ? clause.and(
                clause.eq('channelThreadChannelId', channelId),
                involved
              )
            : involved,
        })
      )
    ),
  };
}
