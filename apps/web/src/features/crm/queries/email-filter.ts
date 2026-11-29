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

/**
 * Builders for the soup `/soup/ast` raw email-filter tree (`ef`). Mirrors
 * the Rust `Expr<EmailLiteral>` serialization so the FE can construct an
 * email-filter tree composed with the `ecd` / `eca` CRM scope.
 *
 * Wire shape:
 *   Or(a, b) → { "|": [a, b] }
 *   Literal(EmailLiteral::Sender(Email::Complete("..."))) →
 *     { l: { Sender: { Complete: "..." } } }
 */

type EmailValue = { Complete: string } | { Domain: string };

/**
 * OR-tree across Sender / Cc / Bcc / Recipient for a single email value.
 * Mirrors the Rust `any_direction(e)` helper in `item_filters::ast::email`.
 */
function anyDirection(value: EmailValue): unknown {
  return {
    '|': [
      {
        '|': [{ l: { Sender: value } }, { l: { Cc: value } }],
      },
      {
        '|': [{ l: { Bcc: value } }, { l: { Recipient: value } }],
      },
    ],
  };
}

/** Any-direction match for a single fully-qualified email address. */
export function emailFilterForAddress(email: string): unknown {
  return anyDirection({ Complete: email });
}

/**
 * Any-direction match for any of the given domains. Returns `undefined`
 * when the list is empty so the caller can skip setting `ef` entirely.
 */
export function emailFilterForDomains(domains: string[]): unknown | undefined {
  if (domains.length === 0) return undefined;
  const trees = domains.map((d) => anyDirection({ Domain: d }));
  return trees.reduce((acc, cur) => ({ '|': [acc, cur] }));
}

/** Signal-only leaf — matches the server-side `t.is_signal` flag. */
function emailFilterForSignal(): unknown {
  return { l: { Importance: true } };
}

/** AND-combine filter trees, skipping undefined operands. */
function andEmailFilters(
  ...trees: (unknown | undefined)[]
): unknown | undefined {
  const present = trees.filter((t) => t !== undefined);
  if (present.length === 0) return undefined;
  return present.reduce((acc, cur) => ({ '&': [acc, cur] }));
}

export type EmailView = 'team' | 'me';
export type EmailSignalView = 'signal' | 'all';

/** How a company's or contact's mail list reads. */
export type CrmEmailListState = {
  view: EmailView;
  signalView: EmailSignalView;
  primaryLinkId: string | undefined;
};

/** Every non-email Soup target pinned to an id that cannot exist. */
const NO_OTHER_TARGETS = {
  calf: { l: { id: NIL_UUID } },
  df: { l: { id: NIL_UUID } },
  chanf: { l: { ChannelId: NIL_UUID } },
  cthf: { l: { ThreadId: NIL_UUID } },
  cf: { l: { cid: NIL_UUID } },
  pf: { l: { pid: NIL_UUID } },
  callf: { l: { CallId: NIL_UUID } },
  ccf: { l: { id: NIL_UUID } },
  fef: { l: { id: NIL_UUID } },
};

/**
 * The REST args of a company's (`ecd`) or contact's (`eca`) mail. `me` ANDs
 * the caller's mailbox owner into `ef` and `signal` an Importance leaf, which
 * the CRM scope tree follows, as REST does.
 */
export function crmEmailListArgs(
  scope: { ecd: string[] } | { eca: string[] },
  state: CrmEmailListState
) {
  const signal =
    state.signalView === 'signal' ? emailFilterForSignal() : undefined;
  return {
    params: { limit: 100, sort_method: 'updated_at' as const },
    body: {
      ...NO_OTHER_TARGETS,
      emailView: 'all' as const,
      ...scope,
      ef: andEmailFilters(
        signal,
        state.view === 'me'
          ? { l: { Owner: state.primaryLinkId ?? NIL_UUID } }
          : undefined
      ),
    },
  };
}

/**
 * `crmEmailListArgs` as the GraphQL Soup input, which keeps the same scope
 * and filter pair as before. With no values it matches nothing; those lists
 * are disabled, so nothing reads that input.
 */
export function crmEmailListSoupInput(
  scope: { domains: string[] } | { addresses: string[] },
  state: CrmEmailListState
): { initial: SoupInitialInput } {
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
    initial: {
      limit: 100,
      expand: true,
      sortMethod: 'UPDATED_AT',
      emailView: 'ALL',
      filters: graphqlTargetFilters(
        { ...NO_OTHER_TARGET_TREES, ef: scoped ? undefined : NO_EMAIL_TREE },
        { crmScopedEmail: scoped }
      ),
    },
  };
}
