import {
  type SearchOperatorFilters,
  type SearchOperatorLookup,
  searchOperatorFilters,
} from './search-operator-filters';
import { searchQueryParts } from './search-operators';

/** Names typed operators reach in the cases below. */
export const SEARCH_BROWSE_LOOKUP: SearchOperatorLookup = {
  userId: 'macro|viewer@example.com',
  tags: (name) =>
    (
      ({
        finance: [{ propertyId: 'tags-1', optionId: 'finance-1' }],
        legal: [{ propertyId: 'tags-1', optionId: 'legal-1' }],
        q3: [{ propertyId: 'tags-1', optionId: 'q3-1' }],
      }) as Record<string, { propertyId: string; optionId: string }[]>
    )[name.toLowerCase()] ?? [],
  inboxes: (address) => (address === 'ana@example.com' ? ['link-ana'] : []),
  channels: (name) =>
    name.toLowerCase() === 'launch' ? ['channel-launch'] : [],
};

const TEXTS = [
  'type:task',
  'type:task OR type:doc',
  'type:task type:email',
  'type:calendar tag:finance',
  'type:doc author:ana@example.com',
  'in:#launch',
  'in:#ops',
  'inbox:ana@example.com',
  'status:in_progress status:completed',
  'tag:finance',
  'tag:finance tag:legal',
  'tag:finance OR tag:legal tag:q3',
  'type:task tag:q3 OR tag:finance tag:legal',
  'tag:travel',
];

/**
 * The operators a search lists by themselves, by case name: none, one type,
 * types, people, places and tag groups, and operators that match nothing.
 */
export function searchBrowseCases(): Record<
  string,
  SearchOperatorFilters | undefined
> {
  const cases: Record<string, SearchOperatorFilters | undefined> = {
    none: undefined,
  };
  for (const text of TEXTS)
    cases[text] = searchOperatorFilters(
      searchQueryParts(text, []).read,
      SEARCH_BROWSE_LOOKUP
    );
  return cases;
}
