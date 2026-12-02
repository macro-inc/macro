import type { NotificationStack } from '@notifications';
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { NotificationSenderIcon } from '../extractors-notification/notification-sender-icon';
import type { Notification } from '../types/notification';

vi.mock('@core/component/UserIcon', () => ({
  UserIcon: (props: { id: string }) => (
    <span data-testid="user-icon">{props.id}</span>
  ),
}));
vi.mock('@channel/Message/BotIcon', () => ({
  BotIcon: (props: { name?: string }) => (
    <span data-testid="bot-icon">{props.name}</span>
  ),
}));

afterEach(cleanup);

const REACTOR = 'macro|reactor@example.com';
const TEAMMATE = 'macro|teammate@example.com';

const reaction = (senderId: string): Notification =>
  ({
    id: crypto.randomUUID(),
    sender_id: senderId,
    notification_metadata: {
      tag: 'channel_message_reaction',
      content: {
        messageId: 'message-1',
        messageContent: 'Shipping it tomorrow',
        emoji: '❤️',
        channelType: 'private',
        channelName: 'Support',
      },
    },
  }) as unknown as Notification;

const stackOf = (notifications: Notification[]) =>
  ({
    type: 'channel_message_reaction',
    notifications,
  }) as unknown as NotificationStack;

describe('NotificationSenderIcon', () => {
  it('follows a row whose newest notification comes from someone else', () => {
    const [notification, setNotification] = createSignal(reaction(TEAMMATE));
    const { getByTestId } = render(() => (
      <NotificationSenderIcon notification={notification()} />
    ));
    expect(getByTestId('user-icon').textContent).toBe(TEAMMATE);

    setNotification(reaction(REACTOR));

    expect(getByTestId('user-icon').textContent).toBe(REACTOR);
  });

  it('keeps the avatar of a row whose newest notification comes from the same sender', () => {
    const [notification, setNotification] = createSignal(reaction(TEAMMATE));
    const { getByTestId } = render(() => (
      <NotificationSenderIcon notification={notification()} />
    ));
    const avatar = getByTestId('user-icon');

    setNotification(reaction(TEAMMATE));

    expect(getByTestId('user-icon')).toBe(avatar);
  });

  it('follows a stack whose one sender changes', () => {
    const [stack, setStack] = createSignal(stackOf([reaction(TEAMMATE)]));
    const { getByTestId } = render(() => (
      <NotificationSenderIcon stack={stack()} />
    ));
    expect(getByTestId('user-icon').textContent).toBe(TEAMMATE);

    setStack(stackOf([reaction(REACTOR)]));

    expect(getByTestId('user-icon').textContent).toBe(REACTOR);
  });
});
