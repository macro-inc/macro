import { t } from '@app/lib/i18n';
import { getDisplayName } from '@core/user';
import { useBotProfile, useLiveBotSender } from '@queries/bots/profiles';
import { queryReadyGate } from '@queries/gate';
import { normalizeMessageSender } from '@queries/messages/message-sender';
import type { MessageContext } from '@queries/preview/types';
import { useUserTeamsQuery } from '@queries/team/teams';
import { Match, Switch } from 'solid-js';
import {
  type PreviewAuthorResolution,
  resolveBotMessageName,
  resolveBotOwnerName,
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
    () => normalizeMessageSender(props.message).sender
  );
  return (
    <>
      {resolveBotMessageName(props.message.sender_id, sender()) ??
        t('common.bot')}
    </>
  );
}

function LiveBotOwnerAuthor(props: { botId: string }) {
  const profile = useBotProfile(() => props.botId);
  const name = () => {
    const found = queryReadyGate(profile) ? profile.data : undefined;
    return (found ? resolveBotOwnerName(found) : undefined) ?? t('common.bot');
  };
  return <>{name()}</>;
}

function LiveTeamOwnerAuthor(props: { teamId: string }) {
  const teams = useUserTeamsQuery();
  const name = () => {
    if (queryReadyGate(teams)) {
      const teamName = teams.data
        .find((team) => team.id === props.teamId)
        ?.name.trim();
      if (teamName) return teamName;
    }
    return t('common.team');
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
      <Match when={asKind(resolution(), 'text')}>
        {(item) => <>{item().text}</>}
      </Match>
      <Match when={asKind(resolution(), 'guest')}>
        {(item) => {
          const label = () => {
            const name = item().name;
            return name ? t('common.guestAuthor', { name }) : t('common.guest');
          };
          return <>{label()}</>;
        }}
      </Match>
      <Match when={asKind(resolution(), 'bot_fallback')}>
        {t('common.bot')}
      </Match>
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
