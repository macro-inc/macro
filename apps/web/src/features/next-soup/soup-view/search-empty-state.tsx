import { DOCS_BASE } from '@app/constants/docs-links';
import EmptyStateNoSearchMatchGraphic from '@design/empty-state-no-search-match.svg';
import { EmptyStatePanel } from '@ui';
import { createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import {
  searchOperatorFix,
  searchWaitReason,
  unmatchedSearchOperator,
} from '../core/search-unmatched';
import { createSearchOperatorValues } from './filters-bar/search-operator-values';
import { useSoupView } from './soup-view-context';

const SEARCH_HINT =
  'Search across messages, documents, tasks, and more. Try a different query or broaden your filters.';

/**
 * What the Search view shows when a typed search lists nothing: what was
 * typed, and why when an operator names nothing or the search waits for a
 * word, with the closest known name as a one-press fix.
 */
export function SearchEmptyState() {
  const soup = useSoupView();
  const unmatched = createMemo(() => {
    const lookup = soup.searchOperatorLookup();
    if (!soup.typedSearch() || !lookup) return undefined;
    return unmatchedSearchOperator(
      soup.searchText(),
      lookup,
      soup.searchBindings()
    );
  });
  const values = createSearchOperatorValues(() => {
    const operator = unmatched();
    return operator?.kind === 'person' ? operator.name : undefined;
  });
  // Matching a name against every channel is work, read more than once.
  const fix = createMemo(() => {
    const operator = unmatched();
    if (!operator) return undefined;
    return searchOperatorFix(soup.searchText(), operator, values());
  });

  const description = () => {
    const operator = unmatched();
    if (operator) return `No ${operator.kind} named “${operator.name}”.`;
    if (!soup.searchAwaitingInput()) return SEARCH_HINT;
    return match(searchWaitReason(soup.searchText(), soup.searchBindings()))
      .with(
        'left-out',
        () => 'Words after a minus are left out. Add a word to search for.'
      )
      .with('sender', () => 'A search by sender needs a word to search for.')
      .with(
        'unfinished',
        () => 'Finish the filter, or add a word to search for.'
      )
      .exhaustive();
  };

  const fixAction = () => {
    const found = fix();
    if (!found) return undefined;
    return {
      label: `Did you mean ${found.label}?`,
      onClick: () => {
        soup.setSearchText(found.text);
        soup.focusSearchField();
      },
    };
  };

  return (
    <EmptyStatePanel
      centered
      graphic={EmptyStateNoSearchMatchGraphic}
      title={`No results for "${soup.searchText().trim()}"`}
      description={description()}
      primaryAction={fixAction()}
      documentationUrl={`${DOCS_BASE}/product/search`}
    />
  );
}
