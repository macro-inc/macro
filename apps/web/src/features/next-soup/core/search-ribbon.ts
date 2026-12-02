import type { TranslationKey } from '@app/lib/i18n';
import {
  type SearchOperatorBinding,
  type SearchOperatorType,
  searchOperatorTypeNamed,
} from './search-operators';
import {
  dropSearchOperators,
  replaceSearchOperator,
  type SearchStarter,
  searchStarterValues,
  toggleSearchOperator,
} from './search-starters';

/**
 * The desktop Search view's ribbon: a tab per kind of item, and beside it the
 * filters that kind can be searched by. Like the phone's starters, each
 * writes operators into the field, which stays the only source of the
 * search.
 */
export const SEARCH_RIBBON_TABS = [
  'all',
  'email',
  'doc',
  'task',
  'channel',
  'call',
  'folder',
] as const satisfies readonly ('all' | SearchOperatorType)[];

export type SearchRibbonTab = (typeof SEARCH_RIBBON_TABS)[number];

/** A ribbon filter: a starter, or Assigned to me (`assignee:me`). */
export type SearchRibbonFilter = SearchStarter | 'assignedToMe';

/**
 * The filters each tab offers, in order: only operators the search can apply
 * to that kind (dates and Unread are Mail's).
 */
export const SEARCH_RIBBON_FILTERS: Record<
  SearchRibbonTab,
  readonly SearchRibbonFilter[]
> = {
  all: ['from', 'date', 'unread'],
  email: ['from', 'date', 'inbox', 'unread'],
  doc: ['author', 'tag'],
  task: ['assignedToMe', 'assignee', 'status', 'priority'],
  channel: ['in', 'from'],
  call: ['from', 'status'],
  folder: ['tag'],
};

export const SEARCH_RIBBON_TAB_LABELS: Record<SearchRibbonTab, TranslationKey> =
  {
    all: 'searchOperators.typeAll',
    email: 'searchOperators.typeEmail',
    doc: 'searchOperators.typeDoc',
    task: 'searchOperators.typeTask',
    channel: 'searchOperators.typeChannel',
    call: 'searchOperators.typeCall',
    folder: 'searchOperators.typeFolder',
  };

/** The starter a ribbon filter writes, for its label and values. */
export const searchRibbonStarter = (
  filter: SearchRibbonFilter
): SearchStarter => (filter === 'assignedToMe' ? 'assignee' : filter);

/** Every starter some tab offers, `type:` aside. */
const RIBBON_STARTERS: readonly SearchStarter[] = [
  ...new Set(
    Object.values(SEARCH_RIBBON_FILTERS).flat().map(searchRibbonStarter)
  ),
];

const isRibbonTab = (
  type: SearchOperatorType
): type is Exclude<SearchRibbonTab, 'all'> =>
  SEARCH_RIBBON_TABS.some((tab) => tab === type);

/**
 * The tab the text's `type:` operators pick: All with none, the kind when
 * they all name one the ribbon has, and none when they name several, a kind
 * without a tab (agents), or a file type.
 */
export function searchRibbonTab(
  text: string,
  bindings: readonly SearchOperatorBinding[] = []
): SearchRibbonTab | undefined {
  const values = searchStarterValues(text, 'type', bindings);
  if (values.length === 0) return 'all';
  const types = new Set(
    values.map(({ value }) => searchOperatorTypeNamed(value))
  );
  if (types.size !== 1) return undefined;
  const [type] = types;
  return type && isRibbonTab(type) ? type : undefined;
}

/**
 * The text with `tab` picked: its `type:` operators replaced by the tab's,
 * written first, and the ribbon's operators the kind can't be searched by
 * taken out, so none is left to read as a word. All keeps them.
 */
export function pickSearchRibbonTab(
  text: string,
  tab: SearchRibbonTab,
  bindings: readonly SearchOperatorBinding[] = []
): string {
  const untyped = replaceSearchOperator(text, 'type', undefined, bindings);
  if (tab === 'all') return untyped;
  const offered = SEARCH_RIBBON_FILTERS[tab].map(searchRibbonStarter);
  const kept = dropSearchOperators(
    untyped,
    RIBBON_STARTERS.filter((starter) => !offered.includes(starter)),
    bindings
  );
  return `type:${tab} ${kept}`;
}

/** Whether the text searches for tasks assigned to the viewer. */
export function isAssignedToMe(
  text: string,
  bindings: readonly SearchOperatorBinding[] = []
): boolean {
  return searchStarterValues(text, 'assignee', bindings).some(
    ({ value }) => value.toLowerCase() === 'me'
  );
}

/** The text with Assigned to me (`assignee:me`) toggled. */
export function toggleAssignedToMe(
  text: string,
  bindings: readonly SearchOperatorBinding[] = []
): string {
  return toggleSearchOperator(text, 'assignee', 'me', bindings);
}
