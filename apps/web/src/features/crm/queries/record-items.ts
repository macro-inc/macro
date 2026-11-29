import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import {
  graphqlTargetFilters,
  joinTrees,
  literalTree,
  notTree,
} from '@queries/soup/graphql/filter-ast';
import type { SoupAstItemsQuery, useSoupItemsQuery } from '@queries/soup/items';
import type {
  GraphqlDocumentLiteral,
  GraphqlEntityFilterAst,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import type { Accessor } from 'solid-js';
import { match } from 'ts-pattern';
import type { CrmRecordScope } from '../core/record';
import { NO_MATCH_TREES } from './no-match-trees';

/**
 * The record as a Soup CRM association: items whose Companies or Contacts
 * property names it, or that reference it, and tasks whose custom entity
 * property names it. A company also matches through every one of its
 * contacts; the server expands and authorizes the record.
 */
export function crmAssociation(scope: CrmRecordScope) {
  return match(scope)
    .with({ type: 'company' }, ({ id }) => ({ company: id }))
    .with({ type: 'contact' }, ({ id }) => ({ contact: id }))
    .exhaustive(() => ({ company: NIL_UUID }));
}

/**
 * How a failed record list presents. A failed continuation page keeps the
 * loaded rows and retries that page. Any other failure, including a refetch
 * after the record became inaccessible, means the loaded rows are no longer
 * current: the list shows the failure and retries the query.
 */
export function recordListFailure(
  source: Pick<SoupAstItemsQuery, 'error' | 'isFetchNextPageError'>
) {
  const failed = source.error != null;
  return {
    isError: failed && !source.isFetchNextPageError,
    isFetchNextPageError: failed && source.isFetchNextPageError,
  };
}

/** Email addresses or domains of the people at the record, as document trees. */
const participantTrees = (scope: CrmRecordScope) =>
  match(scope)
    .with({ type: 'company' }, ({ domains }) =>
      domains.map((domain) =>
        literalTree<GraphqlDocumentLiteral>({
          emailAttachmentParticipant: { domain },
        })
      )
    )
    .with({ type: 'contact' }, ({ emails }) =>
      emails.map((email) =>
        literalTree<GraphqlDocumentLiteral>({
          emailAttachmentParticipant: { complete: email },
        })
      )
    )
    .exhaustive(() => []);

/** The first page of a record list: the newest 100 items. */
const recordSoupInput = (
  filters: GraphqlEntityFilterAst,
  emailView?: 'ALL'
): SoupInitialInput => ({
  limit: 100,
  expand: true,
  sortMethod: 'UPDATED_AT',
  emailView,
  filters,
});

/**
 * Non-task documents associated with the record, plus attachments of emails
 * exchanged with its people.
 */
export function recordFilesSoupInput(scope: CrmRecordScope) {
  const associated = [
    literalTree<GraphqlDocumentLiteral>({
      crmAssociated: crmAssociation(scope),
    }),
    ...participantTrees(scope),
  ].reduce((left, right) => joinTrees('or', left, right));
  return recordSoupInput(
    graphqlTargetFilters({
      ...NO_MATCH_TREES,
      df: joinTrees(
        'and',
        notTree(literalTree<GraphqlDocumentLiteral>({ subType: 'TASK' })),
        associated
      ),
    })
  );
}

/**
 * Calls associated with the record. Calls are linked to the CRM records of
 * their participants when they end, and call threads can mention the record.
 */
export function recordCallsSoupInput(scope: CrmRecordScope) {
  const { callf: _calls, ...others } = NO_MATCH_TREES;
  return recordSoupInput(
    graphqlTargetFilters(others, { crmAssociation: crmAssociation(scope) })
  );
}

/**
 * Items of any type associated with the record: files, tasks, chats,
 * projects, email threads, channels, channel messages, calls, events, and
 * other CRM records whose discussions reference it. Initiatives and database
 * rows are opt-in Soup sources this input does not request.
 */
export function recordReferencesSoupInput(scope: CrmRecordScope) {
  return recordSoupInput(
    graphqlTargetFilters(
      { crmf: literalTree({ include: true }) },
      { crmAssociation: crmAssociation(scope) }
    ),
    'ALL'
  );
}

/** The input of a record list with no record: every target matches nothing. */
export const noRecordItemsSoupInput = () =>
  recordSoupInput(graphqlTargetFilters(NO_MATCH_TREES));

/**
 * A record list over `build`. With no record the list is disabled and its
 * input matches nothing.
 */
function useRecordItemsQuery(
  createQuery: typeof useSoupItemsQuery,
  scope: Accessor<CrmRecordScope | undefined>,
  build: (scope: CrmRecordScope) => SoupInitialInput
) {
  return createQuery(
    () => {
      const current = scope();
      return current ? build(current) : noRecordItemsSoupInput();
    },
    () => ({ enabled: !!scope() })
  );
}

/** Files associated with a CRM record. */
export const useRecordFilesQuery = (
  createQuery: typeof useSoupItemsQuery,
  scope: Accessor<CrmRecordScope | undefined>
) => useRecordItemsQuery(createQuery, scope, recordFilesSoupInput);

/** Items of any type associated with a CRM record. */
export const useRecordReferencesQuery = (
  createQuery: typeof useSoupItemsQuery,
  scope: Accessor<CrmRecordScope | undefined>
) => useRecordItemsQuery(createQuery, scope, recordReferencesSoupInput);

/** Calls associated with a CRM record. */
export const useRecordCallsQuery = (
  createQuery: typeof useSoupItemsQuery,
  scope: Accessor<CrmRecordScope | undefined>
) => useRecordItemsQuery(createQuery, scope, recordCallsSoupInput);
