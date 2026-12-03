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
import { NO_EMAIL_TREE, NO_OTHER_TARGET_TREES } from './no-match-trees';

export type EmailView = 'team' | 'me';
export type EmailSignalView = 'signal' | 'all';

/** How a company's or contact's mail list reads. */
export type CrmEmailListState = {
  view: EmailView;
  signalView: EmailSignalView;
  primaryLinkId: string | undefined;
  /** Threads a page asks for; the Emails lists read 100 at a time. */
  pageSize?: number;
};

/**
 * The Soup input of a company's (`domains`) or contact's (`addresses`) mail.
 * `me` ANDs the caller's mailbox owner into the email tree and `signal` an
 * importance leaf; the CRM scope tree follows them. With no values it
 * matches nothing; those lists are disabled, so nothing reads that input.
 */
export function crmEmailListSoupInput(
  scope: { domains: string[] } | { addresses: string[] },
  state: CrmEmailListState
): SoupInitialInput {
  const callerTrees: FilterTree<GraphqlEmailLiteral>[] = [];
  if (state.signalView === 'signal')
    callerTrees.push(literalTree({ importance: true }));
  if (state.view === 'me')
    callerTrees.push(literalTree({ owner: state.primaryLinkId ?? NIL_UUID }));
  const callerTree = callerTrees.length
    ? callerTrees.reduce((left, right) => joinTrees('and', left, right))
    : undefined;
  const scoped = crmScopedEmail(scope, callerTree);
  return {
    limit: state.pageSize ?? 100,
    expand: true,
    sortMethod: 'UPDATED_AT',
    emailView: 'ALL',
    filters: graphqlTargetFilters(
      { ...NO_OTHER_TARGET_TREES, ef: scoped ? undefined : NO_EMAIL_TREE },
      { crmScopedEmail: scoped }
    ),
  };
}
