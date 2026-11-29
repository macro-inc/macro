import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import type { GraphqlEntityFilterAst } from '@service-storage/graphql/generated/graphql';

// Each reader takes a GraphQL Soup input (`{ initial: { filters } }`) and
// answers which mounted lists a CRM write must read again.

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

/** An expression that pins its target to the nil ID matches no record. */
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

/** Contacts are an explicit Soup target; an absent or excluded target cannot change. */
export function inputCanIncludeCrmContacts(input: unknown): boolean {
  const contacts = inputFilters(input)?.crmContactFilter;
  return contacts != null && !graphqlExcludesCrmRecords(contacts);
}

/** A list that can show companies or contacts; contacts are opt-in, unlike
 * companies in a general Soup list. */
export function inputCanIncludeCrm(input: unknown): boolean {
  const filters = inputFilters(input);
  if (!filters) return false;
  const companies = filters.crmCompanyFilter;
  const excludesCompanies =
    companies != null && graphqlExcludesCrmRecords(companies);
  return !(excludesCompanies && !inputCanIncludeCrmContacts(input));
}

/**
 * A list that reads mail by a CRM scope. A builder with no domains or
 * addresses sets no scope; that list is disabled, so it never needs a read.
 */
export function inputReadsContributionEmail(input: unknown): boolean {
  return inputFilters(input)?.emailFilter?.crmScope != null;
}

/** A CRM email list (a company's or contact's mail) or CRM activity, which
 * show mail by the company's email policy. */
export function inputReadsCrmEmail(input: unknown): boolean {
  return (
    inputReadsContributionEmail(input) ||
    inputFilters(input)?.crmAssociation != null
  );
}

/**
 * A list that reads email on one of `domains`: the company-email lists
 * (`company-emails.ts`) by their CRM scope, which the input holds lowercased
 * and so matches `domains` in any case, and any email tree naming one.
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
