import { DOCS_BASE } from '@app/constants/docs-links';
import { EMAIL_TAB_LABELS } from '@app/features/email-view/constants';
import { emailTabSearchUpdate } from '@app/features/email-view/email-route';
import type { EmailUnsearchedFolder } from '@app/features/email-view/search/email-search-operators';
import { parseEmailSearch } from '@app/features/email-view/search/email-search-scope';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useUserId } from '@core/context/user';
import { debouncedDependent } from '@core/util/debounce';
import EmptyStateNoSearchMatchGraphic from '@design/empty-state-no-search-match.svg';
import { namedPeopleQueryOptions } from '@queries/contacts/named-people';
import { useEmailUserLabelsQuery } from '@queries/email/labels';
import { ApiLabelType } from '@service-email/generated/schemas';
import { useQueries } from '@tanstack/solid-query';
import { EmptyStatePanel, PillButton } from '@ui';
import { type Accessor, createMemo, Show } from 'solid-js';
import { match } from 'ts-pattern';
import {
  searchOperatorIndexes,
  searchQueryParts,
} from '../core/search-operators';
import {
  searchOperatorFix,
  searchPersonNames,
  searchWaitReason,
  unmatchedSearchOperator,
} from '../core/search-unmatched';
import { createSearchOperatorValues } from './filters-bar/search-operator-values';
import { searchWaitMessage } from './search-wait-message';
import { useSoupView } from './soup-view-context';

/** How long typing settles before a name is asked, as the lookup waits. */
const NAMES_DEBOUNCE_MS = 300;

/** An `in:` whose value has no `#`, which names a channel or a mail label. */
const IN_WITHOUT_HASH = /(^|\s)-?in:[^#\s]/i;

/**
 * The names of the labels in the caller's inboxes, read while `enabled`:
 * every label, which `in:` reaches as the search service does, and the ones
 * people made, which are offered as fixes. Undefined until the read answers,
 * so no name is called missing before then.
 */
function useMailLabelNames(enabled: Accessor<boolean>) {
  const labels = useEmailUserLabelsQuery(enabled);
  return () => {
    if (!labels.isSuccess) return undefined;
    const all = labels.data.labels;
    return {
      all: all.map((label) => label.name),
      made: all
        .filter((label) => label.type === ApiLabelType.User)
        .map((label) => label.name),
    };
  };
}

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
  // `in:` without `#` names a channel or a mail label; the labels are read
  // only for such a search.
  const labelNames = useMailLabelNames(
    () => soup.typedSearch() && IN_WITHOUT_HASH.test(soup.searchText())
  );
  const labelsNamed = (name: string) =>
    labelNames()?.all.filter(
      (label) => label.toLowerCase() === name.toLowerCase()
    );
  const unmatched = createMemo(() => {
    const lookup = soup.searchOperatorLookup();
    if (!soup.typedSearch() || !lookup) return undefined;
    return unmatchedSearchOperator(
      soup.searchText(),
      { ...lookup, people: namedPeople, labels: labelsNamed },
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
    return searchOperatorFix(soup.searchText(), operator, {
      ...values(),
      labels: labelNames()?.made ?? [],
    });
  });

  const description = () => {
    const operator = unmatched();
    if (operator) {
      const name = operator.name;
      return (
        match(operator.kind)
          .with('tag', () => t('searchResults.noTagNamed', { name }))
          .with('channel', () => t('searchResults.noChannelNamed', { name }))
          .with('channel-or-label', () =>
            t('searchResults.noChannelOrLabelNamed', { name })
          )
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
    return searchWaitMessage(
      searchWaitReason(
        soup.searchText(),
        soup.searchBindings(),
        soup.searchOperatorLookup()
      )
    );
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

  // A folder the search index never holds (`in:trash`), read as Mail reads
  // it (the last `in:` wins), so finding nothing there isn't taken for no
  // such mail. A search that leaves mail out (`type:task`) reads `in:trash`
  // as a word, as the service does.
  const unsearchedFolder = () => {
    if (!soup.typedSearch()) return undefined;
    const text = soup.searchText();
    const read = searchQueryParts(text, soup.searchBindings()).read;
    if (!searchOperatorIndexes(read).includes('email')) return undefined;
    return parseEmailSearch(text).unsearched;
  };
  const { openWithSplit } = useSplitLayout();
  // Opens Mail on that folder, as the sidebar opens it on a tab. A Mail split
  // already open takes the folder where it is, with Shift too; otherwise
  // Shift opens Mail beside Search.
  const openFolder = (folder: EmailUnsearchedFolder, event: MouseEvent) => {
    const mail = { type: 'component', id: 'mail' } as const;
    const openMail = globalSplitManager()?.findOpenView(mail)?.topLevelSplit;
    openWithSplit(mail, {
      handle: openMail,
      preferNewSplit: !openMail && event.shiftKey,
      resume: false,
      search: emailTabSearchUpdate(folder),
      mergeHistory: false,
      allowDuplicate: false,
    });
    openMail?.activate();
  };

  return (
    <Show
      when={unsearchedFolder()}
      fallback={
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
      }
    >
      {(folder) => (
        <EmptyStatePanel
          centered
          graphic={EmptyStateNoSearchMatchGraphic}
          title={t('searchResults.unsearchedFolder', {
            folder: EMAIL_TAB_LABELS[folder()],
          })}
          primaryActionContent={
            <PillButton
              tone="cta"
              onClick={(event) => openFolder(folder(), event)}
            >
              {t('searchResults.openFolder', {
                folder: EMAIL_TAB_LABELS[folder()],
              })}
            </PillButton>
          }
          documentationUrl={`${DOCS_BASE}/product/search`}
          documentationLabel={t('searchResults.documentation')}
        />
      )}
    </Show>
  );
}
