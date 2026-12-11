import { emailTabSearchUpdate } from '@app/features/email-view/email-route';
import type { EmailUnsearchedFolder } from '@app/features/email-view/search/email-search-operators';
import { parseEmailSearch } from '@app/features/email-view/search/email-search-scope';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useOptionalChannelDirectory } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { debouncedDependent } from '@core/util/debounce';
import { useQueryAccount } from '@queries/auth/use-query-account';
import { joinedChannelNamesQueryOptions } from '@queries/channel/joined-names';
import { namedPeopleQueryOptions } from '@queries/contacts/named-people';
import { useEmailUserLabelsQuery } from '@queries/email/labels';
import { queryReadyGate } from '@queries/gate';
import { ApiLabelType } from '@service-email/generated/schemas/apiLabelType';
import { useQueries, useQuery } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import type { SearchOperatorChannel } from '../core/search-operator-completions';
import type { SearchOperatorLookup } from '../core/search-operator-filters';
import {
  type SearchOperatorBinding,
  searchOperatorIndexes,
  searchOperatorsApart,
  searchQueryParts,
} from '../core/search-operators';
import {
  searchOperatorFix,
  searchPersonNames,
  type UnmatchedSearchOperator,
  unmatchedSearchOperator,
} from '../core/search-unmatched';
import { createSearchOperatorValues } from './filters-bar/search-operator-values';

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
    const all = labels.isSuccess ? labels.data?.labels : undefined;
    if (!all) return undefined;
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

/** What Search says of an operator that names nothing. */
export function unmatchedSearchMessage(
  operator: UnmatchedSearchOperator
): string {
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

/**
 * Why a typed search found nothing, as Search reads it on every surface: an
 * operator that names nothing (`tag:`, `in:`, `inbox:`, a person), with the
 * closest known name as a fix, a mail folder the search never holds
 * (`in:trash`), which Mail opens, or operators that share no kind of item.
 * Operators apart find nothing whatever their names name, so no name is
 * asked or called missing beside them. Read only while `enabled` (typed
 * search).
 */
export function createSearchEmptyReading(options: {
  text: Accessor<string>;
  bindings: Accessor<readonly SearchOperatorBinding[]>;
  lookup: Accessor<SearchOperatorLookup | undefined>;
  enabled: Accessor<boolean>;
}) {
  // Operators that share no kind of item, so nothing can match them all.
  const apart = createMemo(() => {
    if (!options.enabled()) return undefined;
    return searchOperatorsApart(
      searchQueryParts(options.text(), options.bindings()).read
    );
  });
  // Whom each person's name in the search names, as the search service
  // resolves it, asked here with or without a word beside the name.
  const personNames = createMemo(
    () => {
      const lookup = options.lookup();
      if (!options.enabled() || !lookup || apart()) return [];
      return searchPersonNames(options.text(), lookup, options.bindings());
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
    () => options.enabled() && IN_WITHOUT_HASH.test(options.text())
  );
  const labelsNamed = (name: string) =>
    labelNames()?.all.filter(
      (label) => label.toLowerCase() === name.toLowerCase()
    );
  const unmatched = createMemo(() => {
    const lookup = options.lookup();
    if (!options.enabled() || !lookup || apart()) return undefined;
    return unmatchedSearchOperator(
      options.text(),
      { ...lookup, people: namedPeople, labels: labelsNamed },
      options.bindings()
    );
  });
  const values = createSearchOperatorValues(() => {
    const operator = unmatched();
    return operator?.kind === 'person' ? operator.name : undefined;
  });
  // Until the channel directory has paged in every channel, the closest
  // channel is also looked for among the names of every channel joined, read
  // once from the server under the key the lookup reads them by, so the fix
  // doesn't wait for the rest of the directory.
  const directory = useOptionalChannelDirectory();
  const account = useQueryAccount();
  const asksJoinedNames = () => {
    const kind = unmatched()?.kind;
    if (kind !== 'channel' && kind !== 'channel-or-label') return false;
    return !directory || (!directory.complete() && !directory.failed());
  };
  const joined = useQuery(() => {
    const accountId = account()?.userId;
    return {
      ...joinedChannelNamesQueryOptions(accountId ?? ''),
      enabled: accountId !== undefined && asksJoinedNames(),
    };
  });
  const fixChannels = (
    listed: readonly SearchOperatorChannel[]
  ): SearchOperatorChannel[] => {
    if (!asksJoinedNames() || !queryReadyGate(joined)) return [...listed];
    const ids = new Set(listed.map((channel) => channel.id));
    return [
      ...listed,
      ...joined.data.flatMap(({ id, name }) =>
        name && !ids.has(id) ? [{ id, name }] : []
      ),
    ];
  };
  // Matching a name against every channel is work, read more than once.
  const fix = createMemo(() => {
    const operator = unmatched();
    if (!operator) return undefined;
    const known = values();
    return searchOperatorFix(options.text(), operator, {
      ...known,
      channels: fixChannels(known.channels),
      labels: labelNames()?.made ?? [],
    });
  });
  // A folder the search index never holds (`in:trash`), read as Mail reads
  // it (the last `in:` wins), so finding nothing there isn't taken for no
  // such mail. A search that leaves mail out (`type:task`) reads `in:trash`
  // as a word, as the service does.
  const unsearchedFolder = () => {
    if (!options.enabled()) return undefined;
    const text = options.text();
    const read = searchQueryParts(text, options.bindings()).read;
    if (!searchOperatorIndexes(read).includes('email')) return undefined;
    return parseEmailSearch(text).unsearched;
  };
  return { unmatched, fix, unsearchedFolder, apart };
}

/** What Search says of two operators that share no kind of item. */
export function apartSearchMessage([first, second]: [string, string]): string {
  return t('searchResults.operatorsApart', { first, second });
}

/**
 * Opens Mail on `folder`, as the sidebar opens it on a tab. A Mail split
 * already open takes the folder where it is, with Shift too; otherwise
 * Shift opens Mail beside Search.
 */
export function useOpenMailFolder() {
  const { openWithSplit } = useSplitLayout();
  return (folder: EmailUnsearchedFolder, event?: MouseEvent) => {
    const mail = { type: 'component', id: 'mail' } as const;
    const openMail = globalSplitManager()?.findOpenView(mail)?.topLevelSplit;
    openWithSplit(mail, {
      handle: openMail,
      preferNewSplit: !openMail && !!event?.shiftKey,
      resume: false,
      search: emailTabSearchUpdate(folder),
      mergeHistory: false,
      allowDuplicate: false,
    });
    openMail?.activate();
  };
}
