import type {
  GraphqlEntityFilterAst,
  GraphqlSimpleSortMethod,
} from '@service-storage/graphql/generated/graphql';

// Readers over the input a mounted Soup list registers (`{ initial }`, flat
// or grouped), for writes that pick which lists to read again. They take
// `unknown` because the registry holds any list's input.

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** The first-page input a registered list reads, flat or grouped. */
export function soupInitialOf(
  input: unknown
): Record<string, unknown> | undefined {
  if (!isRecord(input) || !isRecord(input.initial)) return undefined;
  return input.initial;
}

/** The filters a registered list's input reads. */
export function soupInputFilters(
  input: unknown
): GraphqlEntityFilterAst | undefined {
  const filters = soupInitialOf(input)?.filters;
  return isRecord(filters) ? (filters as GraphqlEntityFilterAst) : undefined;
}

/** The sort a registered list's input reads. */
export function soupInputSortMethod(
  input: unknown
): GraphqlSimpleSortMethod | undefined {
  const sortMethod = soupInitialOf(input)?.sortMethod;
  return typeof sortMethod === 'string'
    ? (sortMethod as GraphqlSimpleSortMethod)
    : undefined;
}

/** Whether any literal of a GraphQL filter expression, negated or not,
 * passes `matches`. */
export function someGraphqlLiteral(
  expr: unknown,
  matches: (literal: Record<string, unknown>) => boolean
): boolean {
  if (!isRecord(expr)) return false;
  if (isRecord(expr.literal)) return matches(expr.literal);
  const recurse = (child: unknown) => someGraphqlLiteral(child, matches);
  for (const op of ['and', 'or'] as const) {
    const operands = expr[op];
    if (isRecord(operands))
      return recurse(operands.left) || recurse(operands.right);
  }
  return recurse(expr.not);
}

/**
 * Whether a GraphQL filter expression provably selects nothing: a positive
 * literal that passes `excludes`, possibly ANDed with anything. Filter
 * builders exclude a target with a nil-id literal.
 */
export function graphqlExprExcludes(
  expr: unknown,
  excludes: (literal: Record<string, unknown>) => boolean
): boolean {
  if (!isRecord(expr)) return false;
  if (isRecord(expr.literal)) return excludes(expr.literal);
  if (!isRecord(expr.and)) return false;
  return (
    graphqlExprExcludes(expr.and.left, excludes) ||
    graphqlExprExcludes(expr.and.right, excludes)
  );
}

/** The GraphQL sort of each feed a flat list can take inserted rows from. */
export const FEED_SORT_METHODS = {
  notified_at: 'NOTIFIED_AT',
  touched_by_me: 'TOUCHED_BY_ME',
} as const satisfies Record<string, GraphqlSimpleSortMethod>;

/** Whether a registered list's input is sorted by `feed`. */
export function soupInputSortsBy(
  input: unknown,
  feed: keyof typeof FEED_SORT_METHODS
): boolean {
  return soupInputSortMethod(input) === FEED_SORT_METHODS[feed];
}
