import { BotIcon } from '@channel/Message/BotIcon';
import { UserIcon } from '@core/component/UserIcon';
import type { NotificationStack } from '@notifications';
import {
  getNotificationAgentSender,
  getNotificationUserSenderId,
  getUniqueAgentSenders,
  type NotificationAgentSender,
} from '@notifications/notification-sender';
import { Avatar, AvatarGroup } from '@ui';
import { createMemo, For, Match, Show, Switch } from 'solid-js';
import type { Notification } from '../types/notification';
import {
  getGithubSenderAvatarUrl,
  getGithubSenderLogin,
  getUniqueSenderIds,
  isGithubNotificationType,
} from './notification-description-helpers';

interface NotificationSenderIconProps {
  notification?: Notification;
  stack?: NotificationStack;
  size?: 'sm' | 'md' | 'lg';
}

type Sender =
  | { kind: 'user'; id: string }
  | { kind: 'agent'; agent: NotificationAgentSender };

/**
 * One sender's avatar. It follows `sender` as it changes: a row keeps its
 * avatar mounted while its newest notification, and so its sender, changes.
 */
function SenderAvatar(props: { sender: Sender; size: 'sm' | 'md' | 'lg' }) {
  return (
    <Switch>
      <Match when={props.sender.kind === 'user' && props.sender}>
        {(user) => (
          <UserIcon
            id={user().id}
            size={props.size}
            suppressClick
            showTooltip={false}
          />
        )}
      </Match>
      <Match when={props.sender.kind === 'agent' && props.sender}>
        {(sender) => (
          <BotIcon
            name={sender().agent.name}
            avatarUrl={sender().agent.avatarUrl}
            size={props.size}
          />
        )}
      </Match>
    </Switch>
  );
}

/**
 * Displays the sender icon(s) for a notification
 * - Single sender: shows UserIcon, or BotIcon for an agent
 * - Multiple senders: shows overlapping avatars
 */
export function NotificationSenderIcon(props: NotificationSenderIconProps) {
  const size = () => props.size ?? 'sm';

  // GitHub PR notifications always show the GitHub sender's avatar, never the
  // linked Macro user's, mirroring how the description names the GitHub login.
  // GitHub stacks hold a single notification, so the first one is the sender.
  const githubSender = () => {
    const notification = props.notification ?? props.stack?.notifications[0];
    if (
      !notification ||
      !isGithubNotificationType(notification.notification_metadata.tag)
    ) {
      return undefined;
    }

    const imageUrl = getGithubSenderAvatarUrl(notification);
    if (!imageUrl) return undefined;

    return { imageUrl, login: getGithubSenderLogin(notification) };
  };

  const senderIds = () => {
    if (props.notification?.sender_id) {
      const senderId = getNotificationUserSenderId(props.notification);
      return senderId ? [senderId] : [];
    }
    if (props.stack) {
      return getUniqueSenderIds(props.stack.notifications);
    }
    return [];
  };

  // Agents carry no `sender_id`; they come from the notification metadata.
  const agentSenders = (): NotificationAgentSender[] => {
    if (props.notification) {
      const agent = getNotificationAgentSender(props.notification);
      return agent ? [agent] : [];
    }
    if (props.stack) {
      return getUniqueAgentSenders(props.stack.notifications);
    }
    return [];
  };

  const senders = createMemo((): Sender[] => [
    ...senderIds().map((id) => ({ kind: 'user' as const, id })),
    ...agentSenders().map((agent) => ({ kind: 'agent' as const, agent })),
  ]);

  const maxShown = () => (senders().length === 2 ? 2 : 1);
  const remaining = () => Math.max(0, senders().length - maxShown());

  return (
    <Switch>
      <Match when={githubSender()}>
        {(sender) => (
          <Avatar size={size()}>
            <Avatar.Image src={sender().imageUrl} alt={sender().login} />
          </Avatar>
        )}
      </Match>
      <Match when={senders().length === 1 && senders()[0]}>
        {(sender) => <SenderAvatar sender={sender()} size={size()} />}
      </Match>
      <Match when={senders().length > 1}>
        <AvatarGroup size={size()}>
          <For each={senders().slice(0, maxShown())}>
            {(sender) => <SenderAvatar sender={sender} size={size()} />}
          </For>
          <Show when={remaining()}>
            <AvatarGroup.Count size={size()}>+{remaining()}</AvatarGroup.Count>
          </Show>
        </AvatarGroup>
      </Match>
    </Switch>
  );
}
