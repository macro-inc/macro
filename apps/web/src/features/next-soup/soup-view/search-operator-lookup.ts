import { nameAsTyped } from '@app/components/view-shell/search-terms';
import type { SearchOperatorLookup } from '@app/features/next-soup/core/search-operator-filters';
import { useChannelDirectory } from '@core/context/channels';
import { useQuickAccess } from '@core/context/quickAccess';
import { useUserId } from '@core/context/user';
import { useQueryAccount } from '@queries/auth/use-query-account';
import {
  joinedChannelNamesQueryOptions,
  resetJoinedChannelNames,
} from '@queries/channel/joined-names';
import { useMailAccountsQuery } from '@queries/email/mail-accounts';
import { queryReadyGate } from '@queries/gate';
import { onlineManager, useQuery, useQueryClient } from '@tanstack/solid-query';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import { unwrap } from 'solid-js/store';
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
  // Until the directory has loaded, a name the list doesn't have yet reads
  // every joined channel's name from the server, once per stretch of loading.
  const account = useQueryAccount();
  const client = useQueryClient();
  const [wantsNames, setWantsNames] = createSignal(false);
  const loading = () =>
    online() && !directory.complete() && !directory.failed();
  const joinedQuery = useQuery(() => {
    const accountId = account()?.userId;
    return {
      ...joinedChannelNamesQueryOptions(accountId ?? ''),
      enabled: accountId !== undefined && wantsNames() && loading(),
    };
  });
  // The read's channels by name as typed, built once per answer: on a large
  // account it lists thousands, and every keystroke looks names up.
  const joinedByName = createMemo(() => {
    if (!queryReadyGate(joinedQuery)) return undefined;
    const byName = new Map<string, string[]>();
    for (const { id, name } of unwrap(joinedQuery.data)) {
      if (!name) continue;
      const key = nameAsTyped(name).toLowerCase();
      byName.set(key, [...(byName.get(key) ?? []), id]);
    }
    return byName;
  });
  createEffect(
    on(
      directory.complete,
      (complete) => {
        if (!complete) return;
        setWantsNames(false);
        resetJoinedChannelNames(client);
      },
      { defer: true }
    )
  );
  // Asked while a search reads the lookup: start once that read is done.
  const askForNames = () => {
    if (untrack(wantsNames)) return;
    queueMicrotask(() => setWantsNames(true));
  };

  return createMemo(() => {
    const tags = tagFilter.options();
    const tagSets = tagFilter.defByOption();
    const links = queryReadyGate(linksQuery) ? linksQuery.data.links : [];
    const named = channels().filter((channel) => channel.data.name);
    // Only until the directory has loaded: then the list holds every channel.
    const fromServer = directory.complete() ? undefined : joinedByName();
    const pending = {
      tag: online() && tagFilter.loading(),
      inbox: online() && linksQuery.isPending,
      channel: loading() && fromServer === undefined,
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
        const ids = new Set(
          named
            .filter(
              (channel) =>
                nameAsTyped(channel.data.name).toLowerCase() === wanted
            )
            .map((channel) => channel.id)
        );
        for (const id of fromServer?.get(wanted) ?? []) ids.add(id);
        if (ids.size === 0 && pending.channel) askForNames();
        return [...ids];
      },
    };
  });
}
