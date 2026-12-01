import { nameAsTyped } from '@app/components/view-shell/search-terms';
import type { SearchOperatorLookup } from '@app/features/next-soup/core/search-operator-filters';
import {
  type SearchOperatorKnownNames,
  searchOperatorPersonNames,
} from '@app/features/next-soup/core/search-operators';
import { useChannelDirectory } from '@core/context/channels';
import { useQuickAccess } from '@core/context/quickAccess';
import { useUserId } from '@core/context/user';
import { useNamedPeople } from '@queries/contacts/named-people';
import { useMailAccountsQuery } from '@queries/email/mail-accounts';
import { queryReadyGate } from '@queries/gate';
import { onlineManager } from '@tanstack/solid-query';
import { type Accessor, createMemo, createSignal, onCleanup } from 'solid-js';
import type { createTagFilter } from './filters-bar/tag-filter-state';

type TagOptions = ReturnType<ReturnType<typeof createTagFilter>['options']>;
type TagSets = ReturnType<ReturnType<typeof createTagFilter>['defByOption']>;

/** The tags whose whole name is `name`, ignoring case. */
function tagsNamed(tags: TagOptions, tagSets: TagSets, name: string) {
  const wanted = name.toLowerCase();
  return tags.flatMap((option) => {
    const propertyId = tagSets.get(option.id);
    return nameAsTyped(option.label).toLowerCase() === wanted && propertyId
      ? [{ propertyId, optionId: option.id }]
      : [];
  });
}

/** The channels and DMs whose whole name is `name`, ignoring case. */
function channelsNamed(
  channels: readonly { id: string; data: { name?: string | null } }[],
  name: string
) {
  const wanted = name.toLowerCase();
  return channels
    .filter(
      (channel) =>
        !!channel.data.name &&
        nameAsTyped(channel.data.name).toLowerCase() === wanted
    )
    .map((channel) => channel.id);
}

/**
 * What the names typed into Search operators reach, from what the app
 * already holds for the Search filters: the caller's tag options, their
 * inboxes, and the channels and DMs they are in. Names match ignoring case,
 * the whole name, as the search service matches them.
 */
export function createSearchOperatorLookup(
  tagFilter: Pick<
    ReturnType<typeof createTagFilter>,
    'options' | 'defByOption' | 'loading'
  >,
  // The search text, whose people's names the lookup resolves.
  text: Accessor<string> = () => ''
): Accessor<SearchOperatorLookup> {
  const userId = useUserId();
  // A DM goes by the other person's name, as the channel list shows it.
  const channels = useQuickAccess().useList('channel', 'dm').items;
  // Read with the tag and channel names the filters read whole, so a name
  // typed across words beside a person's name leaves no word behind.
  const known: SearchOperatorKnownNames = (operator, name) =>
    (operator === 'tag'
      ? tagsNamed(tagFilter.options(), tagFilter.defByOption(), name)
      : channelsNamed(channels(), name)
    ).length > 0;
  const personNames = createMemo(
    () => searchOperatorPersonNames(text(), known),
    [],
    {
      equals: (previous, next) =>
        previous.length === next.length &&
        previous.every((name, index) => name === next[index]),
    }
  );
  const people = useNamedPeople(userId, personNames);
  const linksQuery = useMailAccountsQuery();
  // Every channel the list can name is in once the directory has loaded.
  const directory = useChannelDirectory();
  // Offline, a read that hasn't answered waits for the network, not for us.
  const [online, setOnline] = createSignal(onlineManager.isOnline());
  onCleanup(onlineManager.subscribe(setOnline));

  return createMemo(() => {
    const tags = tagFilter.options();
    const tagSets = tagFilter.defByOption();
    const links = queryReadyGate(linksQuery) ? linksQuery.data.links : [];
    const named = channels();
    const pending = {
      tag: online() && tagFilter.loading(),
      inbox: online() && linksQuery.isPending,
      channel: online() && !directory.complete() && !directory.failed(),
    };
    return {
      userId: userId() ?? '',
      pending: (kind) => pending[kind],
      // Offline, a name not yet answered waits for the network, not for us.
      people: (name) => {
        const ids = people(name);
        return ids === undefined && !online() ? [] : ids;
      },
      tags: (name) => tagsNamed(tags, tagSets, name),
      inboxes: (address) =>
        links
          .filter((link) => link.email_address.toLowerCase() === address)
          .map((link) => link.id),
      channels: (name) => channelsNamed(named, name),
    };
  });
}
