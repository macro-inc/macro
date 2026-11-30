import { toEmailSearchPeople } from '@app/features/email-view/queries/use-email-search-values';
import type { SearchOperatorValues } from '@app/features/next-soup/core/search-operator-completions';
import { useQuickAccess } from '@core/context/quickAccess';
import { useMailAccountsQuery } from '@queries/email/mail-accounts';
import { queryReadyGate } from '@queries/gate';
import { type Accessor, createMemo } from 'solid-js';
import { createTagOptions } from './tag-filter-state';

/** Who an operator being typed names, by the value typed so far. */
export type SearchOperatorPersonTyping = Accessor<string | undefined>;

/**
 * What the Search field offers as operator values: people as @ mentions find
 * and rank them, read only while `person` gives the value being typed after
 * `assignee:`, `author:` or `from:`; the caller's tag names, inbox
 * addresses, and channels and DMs by the names they show.
 */
export function createSearchOperatorValues(
  person: SearchOperatorPersonTyping
): Accessor<SearchOperatorValues> {
  const people = createSearchPeople(person);
  const tags = createTagOptions().options;
  const linksQuery = useMailAccountsQuery();
  const channels = useQuickAccess().useList('channel', 'dm').items;

  return createMemo(() => ({
    people: people(),
    tags: tags().map((tag) => tag.label),
    inboxes: (queryReadyGate(linksQuery) ? linksQuery.data.links : []).map(
      (link) => link.email_address
    ),
    channels: channels()
      .map((channel) => channel.data.name)
      .filter((name): name is string => Boolean(name)),
  }));
}

/**
 * The values a field that names only people offers, as find in a channel
 * offers `from:`: people as the Search field finds them, and nothing else.
 */
export function createSearchPeopleValues(
  person: SearchOperatorPersonTyping
): Accessor<SearchOperatorValues> {
  const people = createSearchPeople(person);
  return createMemo(() => ({
    people: people(),
    tags: [],
    inboxes: [],
    channels: [],
  }));
}

/**
 * People as @ mentions find and rank them: the people the caller works with,
 * teammates and those they message, before strangers whose name matches as
 * well, since a sender or an assignee is usually someone they work with.
 */
function createSearchPeople(person: SearchOperatorPersonTyping) {
  const namesPerson = () => person() !== undefined;
  const people = useQuickAccess().useList({
    buckets: ['person'],
    searchTerm: () => person() ?? '',
    peopleMode: 'mention',
    enabled: namesPerson,
  });
  return () => (namesPerson() ? toEmailSearchPeople(people.items()) : []);
}
