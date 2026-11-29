import { refreshActiveGraphqlSoupQueries } from './graphql/active-queries';
import { someGraphqlLiteral, soupInputFilters } from './graphql/input-readers';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Whether a Soup AST names a CRM association literal anywhere in its tree. */
function treeNamesCrmAssociation(ast: unknown): boolean {
  if (!isRecord(ast)) return false;
  if ('l' in ast) return isRecord(ast.l) && 'crm' in ast.l;
  if (Array.isArray(ast['&'])) return ast['&'].some(treeNamesCrmAssociation);
  if (Array.isArray(ast['|'])) return ast['|'].some(treeNamesCrmAssociation);
  return treeNamesCrmAssociation(ast['!']);
}

/**
 * Whether a Soup AST body is restricted to items associated with a CRM
 * record, through the top-level scope or a document literal. Membership is
 * resolved by the server, so such lists refetch when associations change.
 */
export function hasCrmAssociation(body: unknown): boolean {
  if (!isRecord(body)) return false;
  return body.crma !== undefined || treeNamesCrmAssociation(body.df);
}

/** `hasCrmAssociation` over a registered list's GraphQL input. */
export function inputHasCrmAssociation(input: unknown): boolean {
  const filters = soupInputFilters(input);
  if (!filters) return false;
  return (
    filters.crmAssociation != null ||
    someGraphqlLiteral(
      filters.documentFilter,
      (literal) => literal.crmAssociated !== undefined
    )
  );
}

type EntityRef = { entity_type: string };

const isCrmRecord = ({ entity_type }: EntityRef) =>
  entity_type === 'crm_company' || entity_type === 'crm_contact';

/**
 * Whether a message mentions or attaches a CRM company or contact; either
 * makes the message an associated item of that record.
 */
export function messageReferencesCrmRecord(message: {
  mentions?: readonly EntityRef[];
  attachments?: readonly EntityRef[];
}): boolean {
  return (
    (message.mentions ?? []).some(isCrmRecord) ||
    (message.attachments ?? []).some(isCrmRecord)
  );
}

/**
 * Refetch every mounted Soup list restricted to a CRM association. Call after
 * a CRM reference, a Companies/Contacts property or a custom entity property
 * changes; lists without an association are left alone.
 */
export async function refreshCrmAssociatedSoupQueries(): Promise<void> {
  await refreshActiveGraphqlSoupQueries({ where: inputHasCrmAssociation });
}
