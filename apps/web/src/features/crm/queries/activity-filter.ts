import {
  joinTrees,
  literalTree,
  notTree,
} from '@queries/soup/graphql/filter-ast';
import type { GraphqlDocumentLiteral } from '@service-storage/graphql/generated/graphql';
import type { FacetFilterTrees } from '../../soup';
import type { CrmActivityTab } from '../core/navigation';
import { NO_MATCH_TREES } from './no-match-trees';

const subType = (value: 'TASK' | 'SNIPPET' | 'SKILL') =>
  literalTree<GraphqlDocumentLiteral>({ subType: value });

/**
 * The CRM activity tab as GraphQL filter trees. The server resolves all
 * visible CRM records before filtering and pagination; the CRM association
 * and email view travel beside the trees.
 */
export function crmActivityTrees(tab: CrmActivityTab): FacetFilterTrees {
  if (tab === 'email') {
    const { ef: _email, ...others } = NO_MATCH_TREES;
    return others;
  }
  if (tab === 'calls') {
    const { callf: _calls, ...others } = NO_MATCH_TREES;
    return others;
  }
  return {
    ...NO_MATCH_TREES,
    df:
      tab === 'tasks'
        ? subType('TASK')
        : joinTrees(
            'and',
            literalTree<GraphqlDocumentLiteral>({ fileType: 'md' }),
            notTree(
              joinTrees(
                'or',
                subType('TASK'),
                joinTrees('or', subType('SNIPPET'), subType('SKILL'))
              )
            )
          ),
  };
}

/** Activity across every visible CRM record. */
export const CRM_ACTIVITY_ASSOCIATION = { activity: true } as const;
