import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import type { GraphqlEntityFilterAst } from '@service-storage/graphql/generated/graphql';

function excludesCrmRecords(filter: unknown): boolean {
  if (typeof filter !== 'object' || filter === null) return false;
  if ('&' in filter && Array.isArray(filter['&']))
    return filter['&'].some(excludesCrmRecords);
  return (
    'l' in filter &&
    typeof filter.l === 'object' &&
    filter.l !== null &&
    'id' in filter.l &&
    filter.l.id === '00000000-0000-0000-0000-000000000000'
  );
}

export function listCanIncludeCrm(body: unknown): boolean {
  if (typeof body !== 'object' || body === null) return false;
  const excludesCompanies = 'ccf' in body && excludesCrmRecords(body.ccf);
  // Contacts are opt-in, unlike companies in a general Soup list.
  const excludesContacts = !listCanIncludeCrmContacts(body);
  return !(excludesCompanies && excludesContacts);
}

/** A CRM email list (a company's or contact's mail) or CRM activity, which
 * show mail by the company's email policy. */
export function listReadsCrmEmail(body: unknown): boolean {
  return (
    typeof body === 'object' &&
    body !== null &&
    ('ecd' in body || 'eca' in body || 'crma' in body)
  );
}

/** Contacts are an explicit Soup target; an absent or excluded target cannot change. */
export function listCanIncludeCrmContacts(body: unknown): boolean {
  return (
    typeof body === 'object' &&
    body !== null &&
    'crmf' in body &&
    body.crmf != null &&
    !excludesCrmRecords(body.crmf)
  );
}

/**
 * A Soup list body that reads email on one of `domains`: the company-email
 * lists built by `useCompanyEmailsQuery` (`company-emails.ts`), the Team
 * view's `ecd` domain widener and the Me view's `ef` tree.
 */
export function isCompanyEmailBody(body: unknown, domains: string[]): boolean {
  if (typeof body !== 'object' || body === null) return false;
  if (
    'ecd' in body &&
    Array.isArray(body.ecd) &&
    body.ecd.some((d) => domains.includes(d as string))
  ) {
    return true;
  }
  if ('ef' in body && body.ef != null) {
    const serialized = JSON.stringify(body.ef);
    // Quote-wrap each domain so "example.com" can't match "sub.example.com".
    return domains.some((d) => serialized.includes(JSON.stringify(d)));
  }
  return false;
}

/** A list that reads mail by a CRM scope (`ecd` or `eca`). */
export function isContributionEmailRead(body: unknown): boolean {
  return (
    typeof body === 'object' &&
    body !== null &&
    ('ecd' in body || 'eca' in body)
  );
}

// The readers below take a GraphQL Soup input (`{ initial: { filters } }`)
// and answer what the REST-body reader of the same name answers for the
// body it translates from, except where a reader says otherwise.

function inputFilters(input: unknown): GraphqlEntityFilterAst | undefined {
  if (typeof input !== 'object' || input === null || !('initial' in input))
    return undefined;
  const initial = input.initial;
  if (typeof initial !== 'object' || initial === null) return undefined;
  return 'filters' in initial
    ? ((initial.filters as GraphqlEntityFilterAst | null | undefined) ??
        undefined)
    : undefined;
}

/** `excludesCrmRecords` over a GraphQL expression. */
function graphqlExcludesCrmRecords(expr: unknown): boolean {
  if (typeof expr !== 'object' || expr === null) return false;
  if ('and' in expr && typeof expr.and === 'object' && expr.and !== null) {
    const { left, right } = expr.and as { left?: unknown; right?: unknown };
    return graphqlExcludesCrmRecords(left) || graphqlExcludesCrmRecords(right);
  }
  return (
    'literal' in expr &&
    typeof expr.literal === 'object' &&
    expr.literal !== null &&
    'id' in expr.literal &&
    expr.literal.id === NIL_UUID
  );
}

/** `listCanIncludeCrmContacts` over a GraphQL Soup input. */
export function inputCanIncludeCrmContacts(input: unknown): boolean {
  const contacts = inputFilters(input)?.crmContactFilter;
  return contacts != null && !graphqlExcludesCrmRecords(contacts);
}

/** `listCanIncludeCrm` over a GraphQL Soup input. */
export function inputCanIncludeCrm(input: unknown): boolean {
  const filters = inputFilters(input);
  if (!filters) return false;
  const companies = filters.crmCompanyFilter;
  const excludesCompanies =
    companies != null && graphqlExcludesCrmRecords(companies);
  return !(excludesCompanies && !inputCanIncludeCrmContacts(input));
}

/**
 * `isContributionEmailRead` over a GraphQL Soup input. An empty `ecd` or
 * `eca` list sets no scope, so this reads false where the REST reader reads
 * true. That is harmless: the CRM mail lists are disabled with no values.
 */
export function inputReadsContributionEmail(input: unknown): boolean {
  return inputFilters(input)?.emailFilter?.crmScope != null;
}

/** `listReadsCrmEmail` over a GraphQL Soup input. An empty `ecd` or `eca`
 * list counts as no scope, as in {@link inputReadsContributionEmail}. */
export function inputReadsCrmEmail(input: unknown): boolean {
  return (
    inputReadsContributionEmail(input) ||
    inputFilters(input)?.crmAssociation != null
  );
}

/**
 * `isCompanyEmailBody` over a GraphQL Soup input. The input holds the CRM
 * scope lowercased, so the scope matches `domains` in any case, where the REST
 * reader matches the case it was given: it refreshes more lists, never fewer.
 */
export function inputReadsCompanyEmail(
  input: unknown,
  domains: string[]
): boolean {
  const email = inputFilters(input)?.emailFilter;
  if (!email) return false;
  const lowered = domains.map((d) => d.toLowerCase());
  if (email.crmScope?.domains?.some((d) => lowered.includes(d))) return true;
  if (email.tree == null) return false;
  const serialized = JSON.stringify(email.tree);
  // Quote-wrap each domain so "example.com" can't match "sub.example.com".
  return domains.some((d) => serialized.includes(JSON.stringify(d)));
}
