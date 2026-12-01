import { clause, eq, type TargetExpr } from './clause';
import {
  ENTITY_ID_FIELDS,
  ENTITY_TARGETS,
  type EntityTarget,
  NIL_ID,
  type Target,
} from './constants';
import type {
  Facet,
  FacetClause,
  FacetClauseDefinition,
  FacetOption,
  FacetSelection,
} from './types';

export function resolveFacetOption<
  TItem,
  TContext,
  TOption extends FacetOption<TItem, TContext>,
>(
  facet: Facet<TItem, TContext, TOption>,
  optionId: string,
  context: TContext
): TOption | undefined {
  if (typeof facet.options === 'function') {
    return facet.options(optionId, context);
  }
  return facet.options.find((candidate) => candidate.id === optionId);
}

export function resolveFacetMode<TItem, TContext>(
  facet: Facet<TItem, TContext>,
  context: TContext
) {
  if (typeof facet.mode === 'function') return facet.mode(context);
  return facet.mode;
}

const resolveClause = <TContext>(
  definition: FacetClauseDefinition<TContext> | undefined,
  context: TContext
): FacetClause => {
  if (definition === undefined) return {};
  if (typeof definition === 'function') return definition(clause, context);
  return definition;
};

// Excludes unused entity targets with a NIL ID filter.
export const confine = (facetClause: FacetClause): FacetClause => {
  const out: FacetClause = { ...facetClause };
  for (const target of ENTITY_TARGETS) {
    if (!(target in out)) {
      out[target] = eq(ENTITY_ID_FIELDS[target], NIL_ID);
    }
  }
  return out;
};

const isEntityTarget = (target: Target): target is EntityTarget =>
  ENTITY_TARGETS.includes(target as EntityTarget);

/** A facet the selection activates: each target's option expressions and how they combine. */
export type ActiveFacet = {
  mode: 'and' | 'or';
  exprsByTarget: Map<Target, TargetExpr[]>;
};

/**
 * The facets a selection activates, in facet order, and the entity targets
 * every restricting facet admits (`undefined` when none restricts).
 */
export const activeFacets = <
  TItem,
  TContext,
  TOption extends FacetOption<TItem, TContext>,
>(
  selection: FacetSelection,
  facets: Facet<TItem, TContext, TOption>[],
  context: TContext
): { active: ActiveFacet[]; allowed: Set<EntityTarget> | undefined } => {
  const active: ActiveFacet[] = [];
  let allowed: Set<EntityTarget> | undefined;

  for (const facet of facets) {
    const activeIds = [...new Set(selection[facet.id] ?? [])].sort();

    if (!activeIds.length) continue;

    const activeOptions = activeIds.flatMap((id) => {
      const option = resolveFacetOption(facet, id, context);
      return option ? [option] : [];
    });
    if (!activeOptions.length) continue;

    const clauses = activeOptions.map((option) =>
      resolveClause(option.clause, context)
    );

    const exprsByTarget = new Map<Target, TargetExpr[]>();
    const facetAllowed = new Set<EntityTarget>();

    for (const clause of clauses) {
      for (const target of Object.keys(clause) as Target[]) {
        if (facet.restrict && isEntityTarget(target)) facetAllowed.add(target);

        const expr = clause[target];
        if (!expr) continue;

        const list = exprsByTarget.get(target) ?? [];
        list.push(expr);
        exprsByTarget.set(target, list);
      }
    }

    if (facet.restrict) {
      allowed =
        allowed === undefined
          ? facetAllowed
          : new Set([...allowed].filter((target) => facetAllowed.has(target)));
    }

    active.push({ mode: resolveFacetMode(facet, context), exprsByTarget });
  }

  return { active, allowed };
};
