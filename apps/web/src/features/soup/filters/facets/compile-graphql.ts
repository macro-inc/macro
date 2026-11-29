import {
  type GraphqlFilterOptions,
  type GraphqlTargetTrees,
  graphqlTargetFilters,
} from '@queries/soup/graphql/filter-ast';
import type { GraphqlEntityFilterAst } from '@service-storage/graphql/generated/graphql';
import type { TargetExpr } from './clause';
import {
  chainFacetTrees,
  compileGraphqlExpr,
  type FacetTree,
  joinFacetTrees,
  nilIdTree,
} from './clause-graphql';
import { activeFacets } from './compile';
import { ENTITY_TARGETS, TARGETS, type Target } from './constants';
import type { Facet, FacetClause, FacetOption, FacetSelection } from './types';

/** Each target's GraphQL filter tree before it is encoded. */
export type FacetFilterTrees = { [T in Target]?: FacetTree<T> };

function setTree<T extends Target>(
  trees: FacetFilterTrees,
  target: T,
  tree: FacetTree<T>
): void {
  (trees as Record<Target, FacetTree<T>>)[target] = tree;
}

/**
 * The GraphQL twin of `compileFacets`: each target's active options combine
 * by their facet's mode, the facets AND together, and targets a restricting
 * facet leaves out match only the nil ID. Encoded with
 * `graphqlFiltersFromFacetTrees`, the result is the JSON the REST compiler's
 * body translates to.
 */
export const compileGraphqlFacets = <
  TItem,
  TContext,
  TOption extends FacetOption<TItem, TContext>,
>(
  selection: FacetSelection,
  facets: Facet<TItem, TContext, TOption>[],
  context: TContext
): FacetFilterTrees => {
  const byTarget = new Map<Target, FacetTree<Target>[]>();
  const { active, allowed } = activeFacets(selection, facets, context);

  for (const { mode, exprsByTarget } of active) {
    for (const [target, exprs] of exprsByTarget) {
      const combined: TargetExpr =
        mode === 'or' ? { or: exprs } : { and: exprs };
      const tree = compileGraphqlExpr(target, combined);
      if (!tree) continue;

      const list = byTarget.get(target) ?? [];
      list.push(tree);
      byTarget.set(target, list);
    }
  }

  const result: FacetFilterTrees = {};

  for (const target of TARGETS) {
    const combined = chainFacetTrees('and', byTarget.get(target) ?? []);
    if (combined) setTree(result, target, combined);
  }

  if (allowed !== undefined) {
    for (const target of ENTITY_TARGETS) {
      if (!allowed.has(target)) setTree(result, target, nilIdTree(target));
    }
  }

  return result;
};

/** The GraphQL twin of `compileClause`. */
export const compileGraphqlClause = (
  optionClause: FacetClause
): FacetFilterTrees => {
  const out: FacetFilterTrees = {};

  for (const target of Object.keys(optionClause) as Target[]) {
    const expr = optionClause[target];
    if (!expr) continue;

    const tree = compileGraphqlExpr(target, expr);
    if (tree) setTree(out, target, tree);
  }

  return out;
};

/** The GraphQL twin of `mergeAst`: `a`'s filter AND `b`'s, per target. */
export const mergeGraphqlFacetTrees = (
  a: FacetFilterTrees,
  b: FacetFilterTrees
): FacetFilterTrees => {
  const out: FacetFilterTrees = { ...a };

  for (const target of Object.keys(b) as Target[]) {
    const incoming = b[target];
    if (!incoming) continue;

    const existing = out[target];
    setTree(
      out,
      target,
      existing ? joinFacetTrees('and', existing, incoming) : incoming
    );
  }

  return out;
};

/**
 * Encodes facet trees, with any filters beside them, as the GraphQL
 * `filters` input, throwing the first rejection among the targets still
 * present.
 */
export function graphqlFiltersFromFacetTrees(
  trees: FacetFilterTrees,
  options?: GraphqlFilterOptions
): GraphqlEntityFilterAst {
  for (const target of TARGETS) {
    const tree = trees[target];
    if (tree?.op === 'rejected') throw tree.error;
  }
  return graphqlTargetFilters(trees as GraphqlTargetTrees, options);
}
