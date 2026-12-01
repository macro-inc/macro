import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import type {
  GraphqlEntityFilterAst,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';

// Each reader takes a GraphQL Soup input (`{ initial: { filters } }`) and
// answers which mounted lists a CRM write must read again.

function initialInput(input: unknown): SoupInitialInput | undefined {
  if (typeof input !== 'object' || input === null || !('initial' in input))
    return undefined;
  const initial = input.initial;
  return typeof initial === 'object' && initial !== null
    ? (initial as SoupInitialInput)
    : undefined;
}

function inputFilters(input: unknown): GraphqlEntityFilterAst | undefined {
  return initialInput(input)?.filters ?? undefined;
}

/** The two operands of an `and` or `or` node, or undefined for another node. */
function operands(expr: object, op: 'and' | 'or'): unknown[] | undefined {
  if (!(op in expr)) return undefined;
  const node = (expr as Record<string, unknown>)[op];
  if (typeof node !== 'object' || node === null) return undefined;
  const { left, right } = node as { left?: unknown; right?: unknown };
  return [left, right];
}

/** A `{ literal: { [field]: value } }` leaf, or undefined for any other node. */
function literal(expr: object): Record<string, unknown> | undefined {
  return 'literal' in expr &&
    typeof expr.literal === 'object' &&
    expr.literal !== null
    ? (expr.literal as Record<string, unknown>)
    : undefined;
}

/** Contacts: a nil ID on an `and` path from the root matches no contact. */
function excludesCrmContacts(expr: unknown): boolean {
  if (typeof expr !== 'object' || expr === null) return false;
  const both = operands(expr, 'and');
  if (both) return both.some(excludesCrmContacts);
  return literal(expr)?.id === NIL_UUID;
}

/** Companies, as the server reads them (`item_filter_index` `crm.rs`
 * `companies_requested`): it collects the IDs under `and` and `or` and skips
 * companies only when they are all nil and the filter does not ask for
 * hidden ones. A filter it cannot read lists companies. */
function excludesCrmCompanies(expr: unknown): boolean {
  const ids: unknown[] = [];
  let hidden = false;
  const read = (node: unknown, underOr: boolean): boolean => {
    if (typeof node !== 'object' || node === null) return false;
    const both = operands(node, 'and');
    if (both) return !underOr && both.every((child) => read(child, false));
    const either = operands(node, 'or');
    if (either) return either.every((child) => read(child, true));
    const leaf = literal(node);
    if (leaf && 'id' in leaf) {
      ids.push(leaf.id);
      return true;
    }
    if (!underOr && leaf && typeof leaf.hidden === 'boolean') {
      hidden ||= leaf.hidden;
      return true;
    }
    return false;
  };
  return (
    read(expr, false) &&
    !hidden &&
    ids.length > 0 &&
    ids.every((id) => id === NIL_UUID)
  );
}

/** Contacts are an explicit Soup target; an absent or excluded target cannot change. */
export function inputCanIncludeCrmContacts(input: unknown): boolean {
  const contacts = inputFilters(input)?.crmContactFilter;
  return contacts != null && !excludesCrmContacts(contacts);
}

/** Companies are in a general Soup list unless its company filter leaves them out. */
export function inputCanIncludeCrmCompanies(input: unknown): boolean {
  if (initialInput(input) === undefined) return false;
  const companies = inputFilters(input)?.crmCompanyFilter;
  return companies == null || !excludesCrmCompanies(companies);
}

/** A list that can show companies or contacts. */
export function inputCanIncludeCrm(input: unknown): boolean {
  return (
    inputCanIncludeCrmCompanies(input) || inputCanIncludeCrmContacts(input)
  );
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
