import {
  clause,
  compileGraphqlClause,
  confine,
  graphqlFiltersFromFacetTrees,
  type TargetExpr,
} from '@app/features/soup/filters';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import type { ConversationSort } from '../core/conversation-list';

/**
 * The owner's chats and agent sessions, newest first. Unlisted sessions, the
 * runs of routines that don't list theirs, are left out unless asked for.
 */
export function agentConversationsSoupInput(
  ownerId: string,
  options: { showUnlistedRuns: boolean; sort?: ConversationSort }
): SoupInitialInput {
  const sessions: TargetExpr[] = [
    clause.eq('includeAgentSessions', true),
    clause.eq('agentSessionOwnerId', ownerId),
  ];
  if (!options.showUnlistedRuns) {
    sessions.push(clause.not(clause.eq('agentSessionVisibility', 'unlisted')));
  }
  return {
    limit: 100,
    expand: true,
    sortMethod: options.sort === 'created' ? 'CREATED_AT' : 'UPDATED_AT',
    filters: graphqlFiltersFromFacetTrees(
      compileGraphqlClause(
        confine({
          cf: clause.eq('chatOwnerId', ownerId),
          asf: clause.and(...sessions),
        })
      )
    ),
  };
}
