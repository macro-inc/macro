import { nameAsTyped } from '@app/components/view-shell/search-terms';
import type { SearchOperatorLookup } from '@app/features/next-soup/core/search-operator-filters';
import { useChannelDirectory } from '@core/context/channels';
import { useQuickAccess } from '@core/context/quickAccess';
import { useUserId } from '@core/context/user';
import { useMailAccountsQuery } from '@queries/email/mail-accounts';
import { queryReadyGate } from '@queries/gate';
import { onlineManager } from '@tanstack/solid-query';
import { type Accessor, createMemo, createSignal, onCleanup } from 'solid-js';
import type { createTagFilter } from './filters-bar/tag-filter-state';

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
  >
): Accessor<SearchOperatorLookup> {
  const userId = useUserId();
  const linksQuery = useMailAccountsQuery();
  // A DM goes by the other person's name, as the channel list shows it.
  const channels = useQuickAccess().useList('channel', 'dm').items;
  // Every channel the list can name is in once the directory has loaded.
  const directory = useChannelDirectory();
  // Offline, a read that hasn't answered waits for the network, not for us.
  const [online, setOnline] = createSignal(onlineManager.isOnline());
  onCleanup(onlineManager.subscribe(setOnline));

  return createMemo(() => {
    const tags = tagFilter.options();
    const tagSets = tagFilter.defByOption();
    const links = queryReadyGate(linksQuery) ? linksQuery.data.links : [];
    const named = channels().filter((channel) => channel.data.name);
    const pending = {
      tag: online() && tagFilter.loading(),
      inbox: online() && linksQuery.isPending,
      channel: online() && !directory.complete() && !directory.failed(),
    };
    return {
      userId: userId() ?? '',
      pending: (kind) => pending[kind],
      tags: (name) => {
        const wanted = name.toLowerCase();
        return tags.flatMap((option) => {
          const propertyId = tagSets.get(option.id);
          return nameAsTyped(option.label).toLowerCase() === wanted &&
            propertyId
            ? [{ propertyId, optionId: option.id }]
            : [];
        });
      },
      inboxes: (address) =>
        links
          .filter((link) => link.email_address.toLowerCase() === address)
          .map((link) => link.id),
      channels: (name) => {
        const wanted = name.toLowerCase();
        return named
          .filter(
            (channel) => nameAsTyped(channel.data.name).toLowerCase() === wanted
          )
          .map((channel) => channel.id);
      },
    };
  });
}
