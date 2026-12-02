import type {
  ConversationPeople,
  MentionPeople,
} from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention';
import type { IUser } from '@core/user/types';
import { idToDisplayName, idToEmail } from '@core/user/util';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery } from '@queries/team/teams';
import type { MessageParent } from '@service-storage/messages';
import { type Accessor, createMemo } from 'solid-js';
import { match, P } from 'ts-pattern';
import {
  type ChannelParticipantsData,
  useChannelParticipants,
} from './use-channel-participants';

/**
 * The people a channel's composers offer: its participants, the only people
 * a message there mentions. Until they load, People waits for them instead of
 * listing no one; a failed read offers Retry.
 */
export function channelMentionPeople(
  participants: ChannelParticipantsData
): ConversationPeople {
  return {
    kind: 'conversation',
    members: participants.loaded() ? participants.users() : undefined,
    failed: participants.failed(),
    retry: participants.retry,
  };
}

/**
 * The people a composer on `parent` offers in the `@`-mention typeahead: a
 * channel's people (`channelMentionPeople`); on a document, project, or call, undefined delegates to
 * the bounded personal directory; on a CRM record, the team that owns it, the only
 * people who can read its discussion. Mirrors `useMessageBotMentionUsers` so
 * that every composer on a parent — root, reply, and edit — suggests the same
 * people without each one resolving them again.
 */
export function useMessageParticipants(
  parent: Accessor<MessageParent>
): Accessor<MentionPeople | undefined> {
  const isChannel = () => parent().type === 'channel';
  const isCrm = () =>
    parent().type === 'crm_company' || parent().type === 'crm_contact';
  const channelParticipants = useChannelParticipants(() =>
    isChannel() ? parent().id : ''
  );
  const team = useCurrentTeamQuery(isCrm);
  const teamMembers = (): IUser[] =>
    queryReadyGate(team) && team.data
      ? team.data.members.map((member) => ({
          id: member.user_id,
          email: idToEmail(member.user_id),
          name: idToDisplayName(member.user_id),
        }))
      : [];

  return createMemo(() =>
    match(parent().type)
      .with('channel', () =>
        channelMentionPeople(channelParticipants)
      )
      .with(P.union('document', 'initiative', 'call'), () => undefined)
      .with(P.union('crm_company', 'crm_contact'), () => teamMembers())
      .exhaustive(() => [])
  );
}
