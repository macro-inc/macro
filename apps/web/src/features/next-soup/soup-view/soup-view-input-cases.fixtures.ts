import type { ListView } from '@app/constants/list-views';
import type { GroupByField } from '@queries/soup/grouped/types';
import { searchBrowseCases } from '../core/search-browse-cases.fixtures';
import {
  searchOperatorQuery,
  withSearchOperatorQuery,
} from '../core/search-operator-filters';
import {
  NIL_UUID,
  type QueryState,
  queryStateFrom,
} from '../filters/filter-store';
import {
  getViewPreset,
  type SoupViewSortMethod,
  VIEW_TAB_PRESETS,
} from '../sidebar/soup-filter-presets';
import type { SoupViewInputOptions } from './soup-view-input';

/** The clock the cases compile at: some presets filter by recency. */
export const SOUP_VIEW_CASES_NOW = new Date('2026-11-29T08:00:00.000Z');

const VIEWER = 'macro|viewer@example.com';

const SORTS: SoupViewSortMethod[] = [
  'viewed_at',
  'created_at',
  'updated_at',
  'viewed_updated',
];

const GROUP_BYS: Record<string, GroupByField> = {
  entity_type: { type: 'entity_type' },
  project: { type: 'project' },
  property: {
    type: 'property',
    propertyDefinitionId: '00000000-0000-4000-800e-000000000001',
    entityType: 'DOCUMENT',
  },
};

/** Every tab's filters, scoped as a view other than Home scopes them. */
function presetStates(): Record<
  string,
  {
    view: ListView;
    state: QueryState;
    sortMethod?: SoupViewSortMethod;
    sortDirection?: 'asc' | 'desc';
  }
> {
  const states: ReturnType<typeof presetStates> = {};
  for (const [view, config] of Object.entries(VIEW_TAB_PRESETS) as [
    ListView,
    (typeof VIEW_TAB_PRESETS)[ListView],
  ][]) {
    for (const tab of Object.keys(config.tabs)) {
      const preset = getViewPreset(view, tab, {
        userId: VIEWER,
        isTeamAdmin: true,
      });
      if (!preset) continue;
      const state = queryStateFrom(preset.filters ?? {});
      states[`${view}.${tab}`] = {
        view,
        state: {
          ...state,
          include: { ...state.include, channelThreadId: [NIL_UUID] },
        },
        sortMethod: preset.sortMethod,
        sortDirection: preset.sortDirection,
      };
    }
  }
  return states;
}

const limitFor = (view: ListView) => (view === 'mail' ? 30 : 100);

/**
 * Soup view inputs over every tab's filters, sorts and server groupings, and
 * Search's operators listed by themselves, by case name. Inputs grouped
 * Soup cannot read are in {@link unsupportedSoupViewInputCases}. Build them
 * under {@link SOUP_VIEW_CASES_NOW}.
 */
export function soupViewInputCases(): Record<string, SoupViewInputOptions> {
  const cases: Record<string, SoupViewInputOptions> = {};
  for (const [name, preset] of Object.entries(presetStates())) {
    const base = {
      state: preset.state,
      limit: limitFor(preset.view),
      sortMethod: preset.sortMethod ?? 'updated_at',
      sortDirection: preset.sortDirection,
    };
    cases[`soup-view.${name}`] = base;
    if (preset.sortMethod) continue;
    for (const sortMethod of SORTS)
      cases[`soup-view.${name}.${sortMethod}`] = { ...base, sortMethod };
    if (base.state.emailView) continue;
    for (const [groupName, groupBy] of Object.entries(GROUP_BYS))
      cases[`soup-view.${name}.grouped.${groupName}`] = { ...base, groupBy };
  }
  const search = getViewPreset('search');
  const searchState = queryStateFrom(search?.filters ?? {});
  for (const [text, operators] of Object.entries(searchBrowseCases())) {
    if (!operators) continue;
    cases[`soup-view.search.operators.${text}`] = {
      state: withSearchOperatorQuery(
        searchState,
        searchOperatorQuery(operators)
      ),
      operators,
      limit: 100,
      sortMethod: 'updated_at',
    };
  }
  return cases;
}

/**
 * Soup view inputs grouped Soup cannot read: a feed-ordered sort or a
 * mailbox, grouped. The list shows their error.
 */
export function unsupportedSoupViewInputCases(): Record<
  string,
  SoupViewInputOptions
> {
  const cases: Record<string, SoupViewInputOptions> = {};
  for (const [name, preset] of Object.entries(presetStates())) {
    const feedOrdered =
      preset.sortMethod === 'touched_by_me' ||
      preset.sortMethod === 'notified_at';
    if (!feedOrdered && !preset.state.emailView) continue;
    cases[`soup-view.${name}.grouped`] = {
      state: preset.state,
      limit: limitFor(preset.view),
      sortMethod: preset.sortMethod ?? 'updated_at',
      sortDirection: preset.sortDirection,
      groupBy: GROUP_BYS.entity_type,
    };
  }
  return cases;
}
