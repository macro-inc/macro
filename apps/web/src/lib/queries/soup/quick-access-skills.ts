import {
  defineQueryFilters,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { isSkillEntity, type SkillEntity } from '@entity';
import { queryReadyGate } from '@queries/gate';
import {
  QUICK_ACCESS_FEED_OPTIONS,
  useSoupItemsQuery,
} from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { createMemo } from 'solid-js';

const STALE_TIME = 5 * 60 * 1000;

/** Skill documents only, recently opened first. */
export const QUICK_ACCESS_SKILLS_INPUT: SoupInitialInput = soupInputFromQuery(
  defineQueryFilters({ include: { subType: ['skill'] } }),
  { limit: 500, sort: { method: 'VIEWED_UPDATED' } }
).initial;

/**
 * Quick Access feed of all skills the user can access — their own plus
 * shared ones.
 *
 * This is the parallel live source feeding the `'skill'` bucket — the
 * recently-viewed history feed only covers skills the user has opened,
 * this one widens the pool so the `/` menu lists shared skills the user has
 * never opened.
 */
export function useQuickAccessSkillsQuery() {
  const query = useSoupItemsQuery(
    () => QUICK_ACCESS_SKILLS_INPUT,
    () => ({ ...QUICK_ACCESS_FEED_OPTIONS, staleTime: STALE_TIME })
  );

  const skills = createMemo<SkillEntity[]>(() =>
    queryReadyGate(query) ? query.data.entities.filter(isSkillEntity) : []
  );

  return { query, skills };
}
