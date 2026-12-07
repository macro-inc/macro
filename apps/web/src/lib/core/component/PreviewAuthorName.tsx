import { getDisplayName } from '@core/user';
import { botOwnerName } from '@entity/owner/owner';
import { useBotProfile, useLiveBotSender } from '@queries/bots/profiles';
import { queryReadyGate } from '@queries/gate';
import {
  getBotDisplayName,
  senderFromStorageId,
} from '@queries/messages/message-sender';
import type { MessageContext } from '@queries/preview/types';
import { useUserTeamsQuery } from '@queries/team/teams';
import { Match, Switch } from 'solid-js';
import {
  type PreviewAuthorResolution,
  resolvePreviewAuthor,
} from './preview-author';

function asKind<K extends PreviewAuthorResolution['kind']>(
  resolution: PreviewAuthorResolution | undefined,
  kind: K
): Extract<PreviewAuthorResolution, { kind: K }> | undefined {
  return resolution?.kind === kind
    ? (resolution as Extract<PreviewAuthorResolution, { kind: K }>)
    : undefined;
}

function LiveBotMessageAuthor(props: { message: MessageContext }) {
  const sender = useLiveBotSender(
    () => props.message.sender ?? senderFromStorageId(props.message.sender_id)
  );
  return <>{getBotDisplayName(props.message.sender_id, sender()) ?? 'Bot'}</>;
}

function LiveBotOwnerAuthor(props: { botId: string }) {
  const profile = useBotProfile(() => props.botId);
  const name = () => {
    const found = queryReadyGate(profile) ? profile.data : undefined;
    return found ? botOwnerName(found) : 'Bot';
  };
  return <>{name()}</>;
}

function LiveTeamOwnerAuthor(props: { teamId: string }) {
  const teams = useUserTeamsQuery();
  const name = () => {
    if (queryReadyGate(teams)) {
      return (
        teams.data.find((team) => team.id === props.teamId)?.name ?? 'Team'
      );
    }
    return 'Team';
  };
  return <>{name()}</>;
}

/**
 * Plain-text author byline for mention previews and embedded cards. Resolves
 * bot message senders and bot/team owners through their live profile caches
 * without ever rendering a raw `bot|<uuid>` principal or suspending the card.
 */
export function PreviewAuthorName(props: {
  messageContext?: MessageContext;
  owner?: string;
}) {
  const resolution = () =>
    resolvePreviewAuthor(
      { messageContext: props.messageContext, owner: props.owner },
      getDisplayName
    );

  return (
    <Switch>
      <Match when={asKind(resolution(), 'text')}>{(item) => item().text}</Match>
      <Match when={asKind(resolution(), 'bot_message')}>
        {(item) => <LiveBotMessageAuthor message={item().message} />}
      </Match>
      <Match when={asKind(resolution(), 'bot_owner')}>
        {(item) => <LiveBotOwnerAuthor botId={item().botId} />}
      </Match>
      <Match when={asKind(resolution(), 'team_owner')}>
        {(item) => <LiveTeamOwnerAuthor teamId={item().teamId} />}
      </Match>
    </Switch>
  );
}
