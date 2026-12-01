import type { Operation } from '@urql/core';
import { valueFromASTUntyped, visit } from 'graphql';
import { NIL } from 'uuid';
import { groupedSoupLogicalViewKey } from '../grouped/graphql-operation-registry';

// Query observers compare context values by identity; preserve it across UI updates.
const NO_TYPES: readonly string[] = [];
const COMPANY_TYPES = ['GraphqlSoupCrmCompany'] as const;
const CONTACT_TYPES = ['GraphqlSoupCrmContact'] as const;
const CRM_TYPES = [...COMPANY_TYPES, ...CONTACT_TYPES] as const;

/** Contacts: a nil ID on an `and` path, or on both sides of an `or`, matches none. */
function excludesCrmContacts(filter: unknown): boolean {
  if (!filter || typeof filter !== 'object') return false;
  if (
    'and' in filter &&
    filter.and &&
    typeof filter.and === 'object' &&
    'left' in filter.and &&
    'right' in filter.and
  )
    return (
      excludesCrmContacts(filter.and.left) ||
      excludesCrmContacts(filter.and.right)
    );
  if (
    'or' in filter &&
    filter.or &&
    typeof filter.or === 'object' &&
    'left' in filter.or &&
    'right' in filter.or
  )
    return (
      excludesCrmContacts(filter.or.left) &&
      excludesCrmContacts(filter.or.right)
    );
  return (
    'literal' in filter &&
    !!filter.literal &&
    typeof filter.literal === 'object' &&
    'id' in filter.literal &&
    filter.literal.id === NIL
  );
}

const children = (
  node: object,
  operator: 'and' | 'or'
): [unknown, unknown] | undefined => {
  if (!(operator in node)) return;
  const pair = (node as Record<string, unknown>)[operator];
  return pair && typeof pair === 'object' && 'left' in pair && 'right' in pair
    ? [pair.left, pair.right]
    : undefined;
};

/** Companies, as the server reads them (`item_filter_index` `crm.rs`
 * `companies_requested`): it collects the IDs under `and` and `or` and skips
 * companies only when they are all nil and the filter does not ask for
 * hidden ones. A filter it cannot read lists companies. */
function excludesCrmCompanies(filter: unknown): boolean {
  if (!filter) return false;
  const ids: unknown[] = [];
  let hidden = false;
  const read = (node: unknown, underOr: boolean): boolean => {
    if (!node || typeof node !== 'object') return false;
    const and = children(node, 'and');
    if (and) return !underOr && and.every((child) => read(child, false));
    const or = children(node, 'or');
    if (or) return or.every((child) => read(child, true));
    const literal =
      'literal' in node && node.literal && typeof node.literal === 'object'
        ? (node.literal as Record<string, unknown>)
        : undefined;
    if (literal && 'id' in literal) {
      ids.push(literal.id);
      return true;
    }
    if (!underOr && literal && typeof literal.hidden === 'boolean') {
      hidden ||= literal.hidden;
      return true;
    }
    return false;
  };
  return (
    read(filter, false) &&
    !hidden &&
    ids.length > 0 &&
    ids.every((id) => id === NIL)
  );
}

/** Use the initial scope for every page; opaque continuation cursors omit filters. */
export function crmExternalWriteTypes(filters: unknown): readonly string[] {
  const companyFilter =
    filters && typeof filters === 'object' && 'crmCompanyFilter' in filters
      ? filters.crmCompanyFilter
      : undefined;
  const contactFilter =
    filters && typeof filters === 'object' && 'crmContactFilter' in filters
      ? filters.crmContactFilter
      : undefined;
  const companies = !excludesCrmCompanies(companyFilter);
  // Contacts are opt-in, unlike companies in a general Soup list.
  const contacts = contactFilter && !excludesCrmContacts(contactFilter);
  if (companies && contacts) return CRM_TYPES;
  if (companies) return COMPANY_TYPES;
  if (contacts) return CONTACT_TYPES;
  return NO_TYPES;
}

/** Durable descriptors omit page-local context; recover it before urql can share a request. */
export function resolveCrmExternalWriteTypes(
  operation: Pick<Operation, 'query' | 'variables'>
): readonly string[] | undefined {
  let found = false;
  const types = new Set<string>();
  visit(operation.query, {
    Field(node) {
      if (node.name.value !== 'soup' && node.name.value !== 'groupSoup') return;
      found = true;
      const argument = node.arguments?.find(
        (argument) => argument.name.value === 'input'
      );
      let input: unknown = argument
        ? valueFromASTUntyped(argument.value, operation.variables ?? {})
        : undefined;
      if (node.name.value === 'groupSoup') {
        const initial = groupedSoupLogicalViewKey(input);
        if (initial) input = JSON.parse(initial);
      }
      const initial =
        input && typeof input === 'object' && 'initial' in input
          ? input.initial
          : undefined;
      // An opaque replayed cursor may outlive every mounted reader. Its precise
      // scope is unavailable, so conservatively protect both CRM record types.
      const dependencies =
        initial && typeof initial === 'object'
          ? crmExternalWriteTypes(
              'filters' in initial ? initial.filters : undefined
            )
          : CRM_TYPES;
      for (const type of dependencies) types.add(type);
    },
  });
  return found ? [...types] : undefined;
}
