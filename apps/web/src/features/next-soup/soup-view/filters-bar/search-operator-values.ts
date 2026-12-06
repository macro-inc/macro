import { nameAsTyped } from '@app/components/view-shell/search-terms';
import { toEmailSearchPeople } from '@app/features/email-view/queries/use-email-search-values';
import type {
  SearchOperatorChannel,
  SearchOperatorPerson,
  SearchOperatorValues,
} from '@app/features/next-soup/core/search-operator-completions';
import { formatLocale, t } from '@app/lib/i18n';
import { useQuickAccess } from '@core/context/quickAccess';
import { useUserId } from '@core/context/user';
import { otherMemberAddresses } from '@core/util/member-address-match';
import type { ChannelEntity } from '@entity';
import { useAgentsQuery } from '@queries/agents/agents';
import { useContactRecipientSource } from '@queries/contacts/recipient-source';
import { useMailAccountsQuery } from '@queries/email/mail-accounts';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { type Accessor, createMemo } from 'solid-js';
import { createTagOptions } from './tag-filter-state';

/** Who an operator being typed names, by the value typed so far. */
export type SearchOperatorPersonTyping = Accessor<string | undefined>;

/**
 * What the Search field offers as operator values: people as the composer's
 * recipient picker finds and ranks them, read only while `person` gives the
 * value being typed after `assignee:`, `author:` or `from:`; the caller's tag
 * names, inbox addresses, and channels and DMs by the names they show.
 */
export function createSearchOperatorValues(
  person: SearchOperatorPersonTyping
): Accessor<SearchOperatorValues> {
  const people = createSearchPeople(person);
  const tags = createTagOptions().options;
  const linksQuery = useMailAccountsQuery();
  const agentsQuery = useAgentsQuery();
  const channels = useQuickAccess().useList('channel', 'dm').items;
  const viewer = useUserId();
  const team = useCurrentTeamQuery();
  const teamName = () =>
    queryReadyGate(team) ? team.data?.team.name : undefined;

  // Channels are their own memo, so a people lookup doesn't rebuild them.
  const channelValues = createMemo(() =>
    operatorChannels(
      channels().map((channel) => channel.data),
      viewer(),
      teamName()
    )
  );

  return createMemo(() => {
    const links = queryReadyGate(linksQuery) ? linksQuery.data.links : [];
    return {
      people: people(),
      tags: tags().map((tag) => tag.label),
      inboxes: links.map((link) => link.email_address),
      ownInboxes: ownInboxAddresses(links, viewer()),
      channels: channelValues(),
      agents: queryReadyGate(agentsQuery)
        ? agentsQuery.data
            .filter(({ bot }) => bot.has_agent && !bot.deleted_at)
            .map(({ bot }) => ({ name: bot.name, handle: bot.handle }))
        : [],
    };
  });
}

/**
 * The addresses of the inboxes `viewer` owns, leaving out those someone
 * shared with them, as the search service reads `from:me`.
 */
export function ownInboxAddresses(
  links: readonly { email_address: string; macro_id: string }[],
  viewer: string | undefined
): string[] {
  if (!viewer) return [];
  const owner = viewer.toLowerCase();
  return links
    .filter((link) => link.macro_id.toLowerCase() === owner)
    .map((link) => link.email_address);
}

/**
 * The channels and DMs `in:#` can name, each told apart from another of the
 * same name by its other members, or its team, as the channel list shows
 * them, with the addresses of its other members, which name it too.
 */
export function operatorChannels(
  channels: readonly ChannelEntity[],
  viewer: string | undefined,
  teamName: string | undefined
): SearchOperatorChannel[] {
  const named = channels.filter((channel) => Boolean(channel.name));
  const key = (channel: ChannelEntity) =>
    nameAsTyped(channel.name).toLowerCase();
  const counts = new Map<string, number>();
  for (const channel of named) {
    counts.set(key(channel), (counts.get(key(channel)) ?? 0) + 1);
  }
  return named.map((channel) => {
    const shared = (counts.get(key(channel)) ?? 0) > 1;
    const memberAddresses = otherMemberAddresses(
      channel.participantIds,
      viewer
    );
    return {
      id: channel.id,
      name: channel.name,
      ...(shared ? { detail: channelDetail(channel, viewer, teamName) } : {}),
      ...(memberAddresses.length > 0 ? { memberAddresses } : {}),
    };
  });
}

/** A channel's other members by address, or its team, or its kind. */
function channelDetail(
  channel: ChannelEntity,
  viewer: string | undefined,
  teamName: string | undefined
): string {
  const others = (channel.participantIds ?? [])
    .filter((id) => id !== viewer)
    .map((id) => id.replace(/^macro\|/, ''));
  if (channel.channelType === 'team') {
    return teamName ?? t('searchOperators.teamChannel');
  }
  if (others.length === 0) {
    return channel.channelType === 'public'
      ? t('searchOperators.publicChannel')
      : t('searchOperators.privateChannel');
  }
  const shown = new Intl.ListFormat(formatLocale(), {
    style: 'short',
    type: 'unit',
  }).format(others.slice(0, 2));
  return others.length > 2
    ? t('searchOperators.channelMembers', {
        names: shown,
        count: others.length - 2,
      })
    : shown;
}

/**
 * The values a field that names only people offers, as find in a channel
 * offers `from:`: `listed` for what is typed after the operator when the
 * field has its own people (a channel's members), else people as the Search
 * field finds them, and nothing else.
 */
export function createSearchPeopleValues(
  person: SearchOperatorPersonTyping,
  listed?: (typed: string) => readonly SearchOperatorPerson[]
): Accessor<SearchOperatorValues> {
  const searched = listed ? undefined : createSearchPeople(person);
  const people = () => {
    const typed = person();
    if (!listed) return searched?.() ?? [];
    return typed === undefined ? [] : [...listed(typed)];
  };
  return createMemo(() => ({
    people: people(),
    tags: [],
    inboxes: [],
    ownInboxes: [],
    channels: [],
  }));
}

/** People as the composer's recipient picker finds and ranks them. */
function createSearchPeople(person: SearchOperatorPersonTyping) {
  const namesPerson = () => person() !== undefined;
  const recipients = useContactRecipientSource({
    search: () => person() ?? '',
    enabled: namesPerson,
    selfId: () => undefined,
    senderDomain: () => undefined,
    includeSelf: () => false,
  });
  return () => (namesPerson() ? toEmailSearchPeople(recipients.items()) : []);
}
