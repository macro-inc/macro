import {
  joinTrees,
  literalTree,
  notTree,
} from '@queries/soup/graphql/filter-ast';
import type { SoupAstBody } from '@queries/soup/items';
import type { GraphqlDocumentLiteral } from '@service-storage/graphql/generated/graphql';
import { NIL_UUID } from '../../next-soup/filters/filter-store';
import type { BackendAstMap, FacetFilterTrees } from '../../soup';
import type { CrmActivityTab } from '../core/navigation';
import { NO_MATCH_TREES } from './no-match-trees';

const NO_CRM_ACTIVITY = {
  calf: { l: { id: NIL_UUID } },
  df: { l: { id: NIL_UUID } },
  chanf: { l: { ChannelId: NIL_UUID } },
  cthf: { l: { ThreadId: NIL_UUID } },
  cf: { l: { cid: NIL_UUID } },
  pf: { l: { pid: NIL_UUID } },
  callf: { l: { CallId: NIL_UUID } },
  ccf: { l: { id: NIL_UUID } },
  fef: { l: { id: NIL_UUID } },
  ef: { l: { ThreadId: NIL_UUID } },
};

/** The server resolves all visible CRM records before filtering and pagination. */
export function crmActivityBody(
  tab: CrmActivityTab
): BackendAstMap & Pick<SoupAstBody, 'crma' | 'emailView'> {
  const base = { ...NO_CRM_ACTIVITY, crma: 'activity' as const };
  if (tab === 'email') {
    const { ef: _email, ...others } = base;
    return { ...others, emailView: 'all' };
  }
  if (tab === 'calls') {
    const { callf: _calls, ...others } = base;
    return others;
  }
  return {
    ...base,
    df:
      tab === 'tasks'
        ? { l: { dst: 'task' } }
        : {
            '&': [
              { l: { ft: 'md' } },
              {
                '!': {
                  '|': [
                    { l: { dst: 'task' } },
                    {
                      '|': [{ l: { dst: 'snippet' } }, { l: { dst: 'skill' } }],
                    },
                  ],
                },
              },
            ],
          },
  };
}

const subType = (value: 'TASK' | 'SNIPPET' | 'SKILL') =>
  literalTree<GraphqlDocumentLiteral>({ subType: value });

/**
 * `crmActivityBody` as GraphQL filter trees. The CRM association and email
 * view travel beside the trees, as `crmActivityFilterOptions` gives them.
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
