import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import {
  crmScopedEmail,
  type FilterTree,
  graphqlTargetFilters,
  joinTrees,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import type {
  GraphqlEmailLiteral,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import type { CrmRecordScope } from '../core/record';
import { NO_EMAIL_TREE, NO_OTHER_TARGET_TREES } from './no-match-trees';
import { crmAssociation } from './record-items';

export type EmailView = 'team' | 'me';
export type EmailSignalView = 'signal' | 'all';

/** How a company's or contact's mail list reads. */
export type CrmEmailListState = {
  view: EmailView;
  signalView: EmailSignalView;
  primaryLinkId: string | undefined;
  /** All of the viewer's own connected mailbox link ids when multi-inbox is active. */
  ownLinkIds?: readonly string[];
  /** Threads a page asks for; the Emails lists read 100 at a time. */
  pageSize?: number;
};

function meOwnerTree(
  state: Pick<CrmEmailListState, 'primaryLinkId' | 'ownLinkIds'>
): FilterTree<GraphqlEmailLiteral> {
  const ids = state.ownLinkIds?.filter(Boolean) ?? [];
  if (ids.length > 1) {
    return ids
      .map((owner) => literalTree<GraphqlEmailLiteral>({ owner }))
      .reduce((left, right) => joinTrees('or', left, right));
  }
  return literalTree({ owner: ids[0] ?? state.primaryLinkId ?? NIL_UUID });
}

/**
 * The Soup input of a company's or contact's mail: team-contributed threads
 * matching its domains or addresses, plus viewer-readable threads linked to
 * the record through the Companies or Contacts property (`crmAssociation`).
 * `me` ANDs the caller's mailbox owner(s) into the email tree and `signal` an
 * importance leaf. Without a loaded record scope it matches nothing; those
 * lists are disabled.
 */
export function crmEmailListSoupInput(
  scope: CrmRecordScope | undefined,
  state: CrmEmailListState
): SoupInitialInput {
  if (!scope) {
    return {
      limit: state.pageSize ?? 100,
      expand: true,
      sortMethod: 'UPDATED_AT',
      emailView: 'ALL',
      filters: graphqlTargetFilters({
        ...NO_OTHER_TARGET_TREES,
        ef: NO_EMAIL_TREE,
      }),
    };
  }
  const callerTrees: FilterTree<GraphqlEmailLiteral>[] = [];
  if (state.signalView === 'signal')
    callerTrees.push(literalTree({ importance: true }));
  if (state.view === 'me') callerTrees.push(meOwnerTree(state));
  const callerTree = callerTrees.length
    ? callerTrees.reduce((left, right) => joinTrees('and', left, right))
    : undefined;
  const scoped = crmScopedEmail(
    scope.type === 'company'
      ? { domains: scope.domains }
      : { addresses: scope.emails },
    callerTree
  );
  return {
    limit: state.pageSize ?? 100,
    expand: true,
    sortMethod: 'UPDATED_AT',
    emailView: 'ALL',
    filters: graphqlTargetFilters(
      { ...NO_OTHER_TARGET_TREES, ef: scoped ? undefined : callerTree },
      { crmAssociation: crmAssociation(scope), crmScopedEmail: scoped }
    ),
  };
}
