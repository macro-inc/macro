import { DOCS_BASE } from '@app/constants/docs-links';
import { t } from '@app/lib/i18n';
import { useUserId } from '@core/context/user';
import { debouncedDependent } from '@core/util/debounce';
import EmptyStateNoSearchMatchGraphic from '@design/empty-state-no-search-match.svg';
import { namedPeopleQueryOptions } from '@queries/contacts/named-people';
import { useQueries } from '@tanstack/solid-query';
import { EmptyStatePanel } from '@ui';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import {
  searchOperatorFix,
  searchPersonNames,
  searchWaitReason,
  unmatchedSearchOperator,
} from '../core/search-unmatched';
import { createSearchOperatorValues } from './filters-bar/search-operator-values';
import { useSoupView } from './soup-view-context';

/** How long typing settles before a name is asked, as the lookup waits. */
const NAMES_DEBOUNCE_MS = 300;

/**
 * Whom each of `names` names, by the rule the search service resolves names
 * with, each read through its own cached query: undefined while a name waits
 * to be asked or answered, when its read failed, or for a name not asked, so
 * only an answer can say a name names nobody.
 */
function useNamesAnswered(
  userId: Accessor<string | undefined>,
  names: Accessor<readonly string[]>
): (name: string) => readonly string[] | undefined {
  const asked = debouncedDependent(names, NAMES_DEBOUNCE_MS);
  const answers = useQueries(() => ({
    queries: asked().map((name) => ({
      ...namedPeopleQueryOptions(userId() ?? '', name),
      enabled: !!userId(),
    })),
  }));
  return (name) => {
    const answer = answers[asked().indexOf(name)];
    return answer?.isSuccess ? answer.data : undefined;
  };
}

/**
 * What the Search view shows when a typed search lists nothing: what was
 * typed, and why when an operator names nothing or the search waits for a
 * word, with the closest known name as a one-press fix.
 */
export function SearchEmptyState() {
  const soup = useSoupView();
  // Whom each person's name in the search names, as the search service
  // resolves it, asked here with or without a word beside the name.
  const personNames = createMemo(
    () => {
      const lookup = soup.searchOperatorLookup();
      if (!soup.typedSearch() || !lookup) return [];
      return searchPersonNames(
        soup.searchText(),
        lookup,
        soup.searchBindings()
      );
    },
    [],
    {
      equals: (previous, next) =>
        previous.length === next.length &&
        previous.every((name, index) => name === next[index]),
    }
  );
  const namedPeople = useNamesAnswered(useUserId(), personNames);
  const unmatched = createMemo(() => {
    const lookup = soup.searchOperatorLookup();
    if (!soup.typedSearch() || !lookup) return undefined;
    return unmatchedSearchOperator(
      soup.searchText(),
      { ...lookup, people: namedPeople },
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
          // A person's name names nobody, or an address is still being typed.
          .with('person', () =>
            name.includes('@')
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
