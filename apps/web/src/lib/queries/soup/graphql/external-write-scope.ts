import type { Operation } from '@urql/core';
import { valueFromASTUntyped, visit } from 'graphql';
import { NIL } from 'uuid';
import { groupedSoupLogicalViewKey } from '../grouped/graphql-operation-registry';

// Query observers compare context values by identity; preserve it across UI updates.
const NO_TYPES: readonly string[] = [];
const COMPANY_TYPES = ['GraphqlSoupCrmCompany'] as const;
const CONTACT_TYPES = ['GraphqlSoupCrmContact'] as const;
const CRM_TYPES = [...COMPANY_TYPES, ...CONTACT_TYPES] as const;
const FOREIGN_ENTITY_TYPES = ['GraphqlSoupForeignEntity'] as const;
const COMPANY_FOREIGN_TYPES = [
  ...COMPANY_TYPES,
  ...FOREIGN_ENTITY_TYPES,
] as const;
const CONTACT_FOREIGN_TYPES = [
  ...CONTACT_TYPES,
  ...FOREIGN_ENTITY_TYPES,
] as const;
const SOUP_TYPES = [...CRM_TYPES, ...FOREIGN_ENTITY_TYPES] as const;

/** A nil ID on an `and` path, or on both sides of an `or`, matches none. */
function excludesIdFilter(filter: unknown): boolean {
  if (!filter || typeof filter !== 'object') return false;
  if (
    'and' in filter &&
    filter.and &&
    typeof filter.and === 'object' &&
    'left' in filter.and &&
    'right' in filter.and
  )
    return (
      excludesIdFilter(filter.and.left) || excludesIdFilter(filter.and.right)
    );
  if (
    'or' in filter &&
    filter.or &&
    typeof filter.or === 'object' &&
    'left' in filter.or &&
    'right' in filter.or
  )
    return (
      excludesIdFilter(filter.or.left) && excludesIdFilter(filter.or.right)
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
  const contacts = contactFilter && !excludesIdFilter(contactFilter);
  if (companies && contacts) return CRM_TYPES;
  if (companies) return COMPANY_TYPES;
  if (contacts) return CONTACT_TYPES;
  return NO_TYPES;
}

/** Empty pages need the same write fence as pages containing a matching record. */
export function soupExternalWriteTypes(filters: unknown): readonly string[] {
  const crmTypes = crmExternalWriteTypes(filters);
  const foreignFilter =
    filters && typeof filters === 'object' && 'foreignEntityFilter' in filters
      ? filters.foreignEntityFilter
      : undefined;
  if (excludesIdFilter(foreignFilter)) return crmTypes;
  if (crmTypes === CRM_TYPES) return SOUP_TYPES;
  if (crmTypes === COMPANY_TYPES) return COMPANY_FOREIGN_TYPES;
  if (crmTypes === CONTACT_TYPES) return CONTACT_FOREIGN_TYPES;
  return FOREIGN_ENTITY_TYPES;
}

/** Durable descriptors omit page-local context; recover it before urql can share a request. */
export function resolveSoupExternalWriteTypes(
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
      // scope is unavailable, so conservatively protect every external-write type.
      const dependencies =
        initial && typeof initial === 'object'
          ? soupExternalWriteTypes(
              'filters' in initial ? initial.filters : undefined
            )
          : SOUP_TYPES;
      for (const type of dependencies) types.add(type);
    },
  });
  return found ? [...types] : undefined;
}
