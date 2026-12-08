import type { ChannelEntity } from '@entity';
import { describe, expect, it } from 'vitest';
import { channelListOrder, sortChannels } from './channel-sort';

const channel = (
  id: string,
  updatedAt: string,
  unread: { createdAt: string; state?: 'unseen' | 'seen' | 'done' }[] = [],
  name = id
) =>
  ({
    id,
    type: 'channel',
    name,
    channelType: 'public',
    updatedAt,
    unreadNotifications: unread.map((notification, index) => ({
      id: `${id}-${index}`,
      state: notification.state ?? 'unseen',
      createdAt: notification.createdAt,
    })),
  }) as ChannelEntity;

const ids = (channels: ChannelEntity[]) => channels.map(({ id }) => id);

describe('sortChannels', () => {
  it('keeps unread channels in place when they get newer messages', () => {
    const before = [
      channel('a', '2026-01-01T10:00:00Z', [
        { createdAt: '2026-01-01T10:00:00Z' },
      ]),
      channel('b', '2026-01-01T10:05:00Z', [
        { createdAt: '2026-01-01T10:05:00Z' },
      ]),
      channel('c', '2026-01-01T10:02:00Z'),
    ];
    expect(ids(sortChannels(before, 'updated_at'))).toEqual(['b', 'c', 'a']);

    const after = [
      channel('a', '2026-01-01T10:10:00Z', [
        { createdAt: '2026-01-01T10:00:00Z' },
        { createdAt: '2026-01-01T10:10:00Z' },
      ]),
      before[1],
      before[2],
    ];
    expect(ids(sortChannels(after, 'updated_at'))).toEqual(['b', 'c', 'a']);
  });

  it('moves a channel up when it first goes unread', () => {
    const channels = [
      channel('a', '2026-01-01T10:10:00Z', [
        { createdAt: '2026-01-01T10:10:00Z' },
      ]),
      channel('b', '2026-01-01T10:05:00Z'),
    ];
    expect(ids(sortChannels(channels, 'updated_at'))).toEqual(['a', 'b']);
  });

  it('sorts read channels by their latest activity', () => {
    const channels = [
      channel('a', '2026-01-01T10:10:00Z', [
        { createdAt: '2026-01-01T10:00:00Z', state: 'seen' },
      ]),
      channel('b', '2026-01-01T10:05:00Z'),
    ];
    expect(ids(sortChannels(channels, 'updated_at'))).toEqual(['a', 'b']);
  });

  it('orders names as the server pages them: case-insensitive, then newest, then larger id', () => {
    const channels = [
      channel('1', '2026-01-01T10:00:00Z', [], 'beta'),
      channel('2', '2026-01-01T10:00:00Z', [], 'Direct message'),
      channel('3', '2026-01-01T10:05:00Z', [], 'direct message'),
      channel('4', '2026-01-01T10:00:00Z', [], 'Alpha'),
      channel('5', '2026-01-01T10:00:00Z', [], 'Direct message'),
    ];
    expect(ids(sortChannels(channels, 'name'))).toEqual([
      '4',
      '1',
      '3',
      '5',
      '2',
    ]);
  });
});

describe('channelListOrder', () => {
  const sortBy = {
    team_channels: 'created_at',
    channels: 'created_at',
    direct_messages: 'updated_at',
    threads: 'viewed_at',
  } as const;

  it('reads a section A to Z when its preferences sort it by name', () => {
    const state = {
      sortBy,
      sectionPreferences: { direct_messages: { sort: 'name' as const } },
    };
    expect(channelListOrder(state, 'direct_messages')).toBe('name');
    expect(channelListOrder(state, 'channels')).toBe('created_at');
    expect(channelListOrder(state, 'threads')).toBe('viewed_at');
  });

  it('follows the timestamp sort once a section picks one again', () => {
    const state = {
      sortBy: { ...sortBy, team_channels: 'viewed_at' as const },
      sectionPreferences: { team_channels: { sort: 'viewed_at' as const } },
    };
    expect(channelListOrder(state, 'team_channels')).toBe('viewed_at');
  });
});
