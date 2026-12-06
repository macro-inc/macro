import { nameAsTyped } from '@app/components/view-shell/search-terms';
import type { SearchOperatorLookup } from '@app/features/next-soup/core/search-operator-filters';
import {
  namesSearchOperatorAgent,
  type SearchOperatorKnownNames,
  searchOperatorPersonNames,
} from '@app/features/next-soup/core/search-operators';
import { useChannelDirectory } from '@core/context/channels';
import { useQuickAccess } from '@core/context/quickAccess';
import { useUserId } from '@core/context/user';
import { useAgentsQuery } from '@queries/agents/agents';
import { useQueryAccount } from '@queries/auth/use-query-account';
import {
  joinedChannelNamesQueryOptions,
  resetJoinedChannelNames,
} from '@queries/channel/joined-names';
import { useNamedPeople } from '@queries/contacts/named-people';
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
  // The agents `agent:` (or an `assignee:` naming no person) can name.
  const agentsQuery = useAgentsQuery();
  const linksQuery = useMailAccountsQuery();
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
    const named = channels();
    const agents = queryReadyGate(agentsQuery)
      ? agentsQuery.data.filter(({ bot }) => bot.has_agent && !bot.deleted_at)
      : undefined;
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
      // Offline, a name not yet answered waits for the network, not for us.
      people: (name) => {
        const ids = people(name);
        return ids === undefined && !online() ? [] : ids;
      },
      tags: (name) => tagsNamed(tags, tagSets, name),
      // Offline, agents not yet loaded name none rather than waiting.
      agents: (name) => {
        if (agents === undefined) return online() ? undefined : [];
        return agents
          .filter(({ bot }) => namesSearchOperatorAgent(name, bot))
          .map(({ bot }) => `bot|${bot.id}`);
      },
      inboxes: (address) =>
        links
          .filter((link) => link.email_address.toLowerCase() === address)
          .map((link) => link.id),
      channels: (name) => {
        const ids = new Set(channelsNamed(named, name));
        for (const id of fromServer?.get(name.toLowerCase()) ?? []) ids.add(id);
        if (ids.size === 0 && pending.channel) askForNames();
        return [...ids];
      },
    };
  });
}
