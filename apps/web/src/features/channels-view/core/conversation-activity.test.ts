import type { ChannelEntity } from '@entity';
import { describe, expect, it } from 'vitest';
import {
  type ConversationActivity,
  showsInFocusedSection,
} from './conversation-activity';

const NOW = Date.parse('2026-12-02T12:00:00Z');

function conversation(
  id: string,
  channelType: ChannelEntity['channelType'],
  updatedAt?: string
): ChannelEntity {
  return {
    id,
    name: id,
    type: 'channel',
    ownerId: 'alice',
    channelType,
    updatedAt,
  };
}

function activity(
  overrides: Partial<ConversationActivity> = {}
): ConversationActivity {
  return {
    now: NOW,
    unreadChannelIds: new Set(),
    isMentioned: () => false,
    isMuted: () => false,
    ...overrides,
  };
}

describe('showsInFocusedSection', () => {
  it('keeps direct messages for a week and channels for a month', () => {
    const shows = (channel: ChannelEntity) =>
      showsInFocusedSection(channel, activity());

    expect(
      shows(conversation('dm', 'direct_message', '2026-11-26T12:00:00Z'))
    ).toBe(true);
    expect(
      shows(conversation('dm', 'direct_message', '2026-11-24T12:00:00Z'))
    ).toBe(false);
    expect(shows(conversation('team', 'team', '2026-11-03T12:00:00Z'))).toBe(
      true
    );
    expect(shows(conversation('team', 'team', '2026-11-01T12:00:00Z'))).toBe(
      false
    );
    expect(shows(conversation('never', 'public'))).toBe(false);
  });

  it('reads the latest message when it is newer than the record', () => {
    const channel = {
      ...conversation('dm', 'direct_message', '2026-10-01T00:00:00Z'),
      latestMessage: {
        messageId: 'm1',
        content: 'hi',
        senderId: 'bob',
        createdAt: '2026-12-01T00:00:00Z',
        mentions: [],
      },
    };

    expect(showsInFocusedSection(channel, activity())).toBe(true);
  });

  it('keeps unread and open conversations however old', () => {
    const old = conversation('old', 'public', '2025-01-01T00:00:00Z');

    expect(
      showsInFocusedSection(
        old,
        activity({ unreadChannelIds: new Set(['old']) })
      )
    ).toBe(true);
    expect(
      showsInFocusedSection(old, activity({ selectedChannelId: 'old' }))
    ).toBe(true);
  });

  it('hides muted conversations, even recent or unread ones, unless they mention the viewer or are open', () => {
    const alerts = conversation('alerts', 'team', '2026-12-02T11:00:00Z');
    const muted = { isMuted: (id: string) => id === 'alerts' };

    expect(
      showsInFocusedSection(
        alerts,
        activity({ ...muted, unreadChannelIds: new Set(['alerts']) })
      )
    ).toBe(false);
    expect(
      showsInFocusedSection(
        alerts,
        activity({ ...muted, isMentioned: (id) => id === 'alerts' })
      )
    ).toBe(true);
    expect(
      showsInFocusedSection(
        alerts,
        activity({ ...muted, selectedChannelId: 'alerts' })
      )
    ).toBe(true);
  });
});
