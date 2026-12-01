import { DOCS_BASE } from '@app/constants/docs-links';
import { t } from '@app/lib/i18n';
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
    if (operator) {
      const name = operator.name;
      return (
        match(operator.kind)
          .with('tag', () => t('searchResults.noTagNamed', { name }))
          .with('channel', () => t('searchResults.noChannelNamed', { name }))
          .with('inbox', () => t('searchResults.noInboxNamed', { name }))
          // A person is named by address; a name with people to pick from,
          // or before the people lookup has answered, is not a missing person.
          .with('person', () =>
            fix() || values().peopleLoading
              ? t('searchResults.notAnAddress', { name })
              : t('searchResults.noPersonNamed', { name })
          )
          .exhaustive()
      );
    }
    if (!soup.searchAwaitingInput()) return t('searchResults.noResultsHint');
    return match(searchWaitReason(soup.searchText(), soup.searchBindings()))
      .with('left-out', () => t('searchResults.waitsLeftOut'))
      .with('sender', () => t('searchResults.waitsSender'))
      .with('unfinished', () => t('searchResults.waitsUnfinished'))
      .exhaustive();
  };

  const fixAction = () => {
    const found = fix();
    if (!found) return undefined;
    return {
      label: t('searchResults.didYouMean', { name: found.label }),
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
      title={t('searchResults.noResultsFor', {
        query: soup.searchText().trim(),
      })}
      description={description()}
      primaryAction={fixAction()}
      documentationUrl={`${DOCS_BASE}/product/search`}
      documentationLabel={t('searchResults.documentation')}
    />
  );
}
