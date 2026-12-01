import type { ChannelMessageEntity, EmailEntity } from '@entity';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { makeCopyPrivateLinkAction } from './make-copy-private-link-action';

const mocks = vi.hoisted(() => ({
  enabled: true,
  copyPrivateLink: vi.fn(),
}));

vi.mock('@app/features/private-links/copy-private-link', async (original) => {
  const { privateLinkTarget } = await import(
    '@app/features/private-links/core/private-link'
  );
  return {
    ...(await original<
      typeof import('@app/features/private-links/copy-private-link')
    >()),
    copyablePrivateLinkTarget: (type: string, id: string, url: string) =>
      mocks.enabled ? privateLinkTarget(type, id, url) : undefined,
    copyPrivateLink: mocks.copyPrivateLink,
  };
});
vi.mock('@core/util/webOrigin', () => ({
  getWebOrigin: () => 'https://macro.com',
}));

const message: ChannelMessageEntity = {
  type: 'channel_message',
  id: 'message-1',
  name: 'Ship it',
  ownerId: 'macro|someone@example.com',
  channelId: 'channel-1',
  channelName: 'launch',
  channelType: 'public',
  messageId: 'message-1',
  threadId: 'thread-1',
  senderId: 'macro|someone@example.com',
  content: 'Ship it',
};

const thread: EmailEntity = {
  type: 'email',
  id: 'thread-1',
  name: 'Quarterly numbers',
  ownerId: 'macro|someone@example.com',
  isRead: true,
  isDraft: false,
  isImportant: false,
  done: false,
};

beforeEach(() => {
  mocks.enabled = true;
  mocks.copyPrivateLink.mockReset().mockResolvedValue(true);
});

describe('makeCopyPrivateLinkAction', () => {
  it('links a message into its channel, where its ordinary link opens', async () => {
    const action = makeCopyPrivateLinkAction({ silent: true });
    expect(action.canExecute(message)).toBe(true);

    expect(await action.execute([message])).toBe(true);
    expect(mocks.copyPrivateLink).toHaveBeenCalledExactlyOnceWith(
      {
        entityType: 'channel',
        entityId: 'channel-1',
        path: '/channel/channel-1?channel_message_id=message-1&channel_thread_id=thread-1',
      },
      { silent: true }
    );
  });

  it('links an email thread as its storage entity', async () => {
    await makeCopyPrivateLinkAction().execute([thread]);
    expect(mocks.copyPrivateLink).toHaveBeenCalledExactlyOnceWith(
      {
        entityType: 'email_thread',
        entityId: 'thread-1',
        path: '/mail/thread-1',
      },
      {}
    );
  });

  it('is not offered with the flag off', async () => {
    mocks.enabled = false;
    const action = makeCopyPrivateLinkAction();
    expect(action.canExecute(message)).toBe(false);
    expect(action.canExecuteByBlock('doc-1', 'md')).toBe(false);
    expect(await action.execute([message])).toBe(false);
    expect(mocks.copyPrivateLink).not.toHaveBeenCalled();
  });
});
