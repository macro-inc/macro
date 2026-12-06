import type { InboxUnreadCount } from '@app/features/notifications-inbox/core/inbox-unread';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useNavigationUnread } from './use-navigation-unread';

type Flag = { enabled: boolean; loading: boolean; payload: undefined };

const mocks = vi.hoisted(() => ({
  passwords: undefined as unknown as () => Flag,
  numbersEnabled: true,
  counts: undefined as unknown as () => readonly InboxUnreadCount[] | undefined,
  views: {} as { channels?: number; mail?: number | null },
  countStreams: 0,
}));

vi.mock('@core/constant/featureFlags', () => ({
  enableNavigationUnreadCounts: 'navigation-unread-counts',
  enablePasswords: 'passwords',
  isFeatureEnabled: (flag: string) =>
    flag === 'navigation-unread-counts' && mocks.numbersEnabled,
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => mocks.passwords,
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user' }));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({}),
  subscribeGraphqlSoupReconnected: () => () => {},
}));
vi.mock('@app/features/notifications-inbox/queries/inbox-unread', () => ({
  createNavigationUnread: () => {
    mocks.countStreams += 1;
    return () => {
      const inbox = mocks.counts();
      return inbox && { inbox, ...mocks.views };
    };
  },
}));

const flag = (enabled: boolean, loading = false): Flag => ({
  enabled,
  loading,
  payload: undefined,
});

let dispose: VoidFunction;
afterEach(() => {
  dispose?.();
  mocks.countStreams = 0;
  mocks.views = {};
});

function setup(options: {
  passwords?: boolean;
  numbersEnabled?: boolean;
  counts?: readonly InboxUnreadCount[];
  homeIsNotifications?: boolean;
  alwaysCount?: boolean;
}) {
  return createRoot((disposer) => {
    dispose = disposer;
    const [counts, setCounts] = createSignal(options.counts);
    mocks.passwords = () => flag(options.passwords ?? false);
    mocks.numbersEnabled = options.numbersEnabled ?? true;
    mocks.counts = counts;
    return {
      unread: useNavigationUnread({
        homeIsNotifications: options.homeIsNotifications,
        alwaysCount: options.alwaysCount,
      }),
      setCounts,
    };
  });
}

const row = (
  type: InboxUnreadCount['type'],
  count: number,
  passwordRequests = false
): InboxUnreadCount => ({ type, passwordRequests, count });

const channelRow = (
  type: 'channel_mention' | 'channel_messages' | 'channel_thread',
  counts: { count: number; chatCount: number }
): InboxUnreadCount => ({ type, passwordRequests: false, ...counts });

describe('useNavigationUnread', () => {
  it.each([false, true])(
    'keeps live dots with numbers off (Home is Notifications: %s)',
    (homeIsNotifications) => {
      const { unread, setCounts } = setup({
        numbersEnabled: false,
        counts: [row('email', 4), row('channel_mention', 1)],
        homeIsNotifications,
      });

      for (const section of ['home', 'notifications', 'channels', 'mail']) {
        expect(unread.has(section)).toBe(true);
        expect(unread.count(section)).toBeUndefined();
      }
      expect(mocks.countStreams).toBe(1);

      setCounts([]);
      expect(unread.has('home')).toBe(false);
      expect(unread.has('mail')).toBe(false);
    }
  );

  it('counts with numbers off when the surface is only a number', () => {
    const { unread } = setup({
      numbersEnabled: false,
      counts: [row('email', 4), row('channel_mention', 1)],
      homeIsNotifications: true,
      alwaysCount: true,
    });

    expect(unread.count('home')).toBe(5);
  });

  it('counts each section from its kinds of inbox row', () => {
    const { unread } = setup({
      counts: [
        row('email', 4),
        channelRow('channel_mention', { count: 1, chatCount: 1 }),
        channelRow('channel_messages', { count: 2, chatCount: 2 }),
        channelRow('channel_thread', { count: 3, chatCount: 1 }),
        row('task', 5),
        row('other', 1),
      ],
    });

    expect(unread.count('notifications')).toBe(16);
    expect(unread.count('channels')).toBe(4);
    expect(unread.count('mail')).toBe(4);
    expect(unread.has('channels')).toBe(true);
    // Home shares the inbox's dot without repeating its number.
    expect(unread.has('home')).toBe(true);
    expect(unread.count('home')).toBeUndefined();
    // Sections with no rows of their own show nothing.
    expect(unread.has('documents')).toBe(false);
    expect(unread.count('documents')).toBeUndefined();
  });

  it("shows the server's own counts of what Channels and Mail list", () => {
    // Two rows of one channel are one conversation, and Mail lists three
    // unread Important threads, one of which has no inbox row.
    mocks.views = { channels: 1, mail: 3 };
    const { unread } = setup({
      counts: [
        row('email', 2),
        channelRow('channel_mention', { count: 1, chatCount: 1 }),
        channelRow('channel_messages', { count: 1, chatCount: 1 }),
      ],
    });

    expect(unread.count('notifications')).toBe(4);
    expect(unread.count('channels')).toBe(1);
    expect(unread.count('mail')).toBe(3);
  });

  it('keeps Mail dark when its list is read, whatever the inbox holds', () => {
    mocks.views = { channels: 0, mail: 0 };
    const { unread } = setup({ counts: [row('email', 2)] });

    expect(unread.has('mail')).toBe(false);
    expect(unread.has('notifications')).toBe(true);
  });

  it('shows no Mail count while the server cannot count Mail', () => {
    mocks.views = { channels: 1, mail: null };
    const { unread } = setup({
      counts: [row('email', 2), row('channel_mention', 1)],
    });

    // Not the inbox's two mail rows: that is a different number.
    expect(unread.has('mail')).toBe(false);
    expect(unread.count('mail')).toBeUndefined();
    expect(unread.count('channels')).toBe(1);
    expect(unread.count('notifications')).toBe(3);
  });

  it('leaves Chat dark for a thread reply, which its sidebar does not show', () => {
    const { unread, setCounts } = setup({
      counts: [channelRow('channel_thread', { count: 1, chatCount: 0 })],
    });

    expect(unread.has('channels')).toBe(false);
    expect(unread.count('channels')).toBe(0);
    expect(unread.has('home')).toBe(true);
    expect(unread.has('notifications')).toBe(true);
    expect(unread.count('notifications')).toBe(1);

    // A reply in the thread mentions the viewer.
    setCounts([channelRow('channel_thread', { count: 1, chatCount: 1 })]);
    expect(unread.has('channels')).toBe(true);

    // The viewer reads the mention; a reaction to their message is left.
    setCounts([channelRow('channel_messages', { count: 1, chatCount: 0 })]);
    expect(unread.has('channels')).toBe(false);
    expect(unread.has('notifications')).toBe(true);
  });

  it.each(['channel_messages', 'channel_mention', 'channel_thread'] as const)(
    'lights Chat for a %s row its sidebar shows',
    (type) => {
      const { unread } = setup({
        counts: [channelRow(type, { count: 1, chatCount: 1 })],
      });
      expect(unread.has('channels')).toBe(true);
      expect(unread.count('channels')).toBe(1);
    }
  );

  it('counts every channel row in Chat from a server that does not tell them apart', () => {
    const { unread } = setup({
      counts: [row('channel_thread', 2), row('email', 1)],
    });
    expect(unread.has('channels')).toBe(true);
    expect(unread.count('channels')).toBe(2);
    expect(unread.has('home')).toBe(true);
    expect(unread.has('mail')).toBe(true);
  });

  it('puts the number on Home where Home stands in for Notifications', () => {
    const { unread } = setup({
      counts: [row('email', 4), row('task', 1)],
      homeIsNotifications: true,
    });

    expect(unread.count('home')).toBe(5);
    expect(unread.has('home')).toBe(true);
  });

  it('follows the counts as they change, section by section', () => {
    const { unread, setCounts } = setup({
      counts: [row('email', 1), row('channel_thread', 1)],
    });
    expect(unread.count('notifications')).toBe(2);

    // The viewer reads the channel thread: only mail is left.
    setCounts([row('email', 1)]);
    expect(unread.count('channels')).toBe(0);
    expect(unread.has('channels')).toBe(false);
    expect(unread.count('mail')).toBe(1);
    expect(unread.count('notifications')).toBe(1);

    setCounts([]);
    expect(unread.has('mail')).toBe(false);
    expect(unread.has('notifications')).toBe(false);
    expect(unread.has('home')).toBe(false);
  });

  it('shows nothing until the first counts arrive', () => {
    const { unread } = setup({ counts: undefined });

    expect(unread.has('notifications')).toBe(false);
    expect(unread.count('notifications')).toBe(0);
  });

  it('counts vault access requests only where the inbox lists them', () => {
    const counts = [row('access_requested', 2, true), row('task', 1)];

    expect(setup({ counts }).unread.count('notifications')).toBe(1);
    dispose();
    expect(
      setup({ passwords: true, counts }).unread.count('notifications')
    ).toBe(3);
  });
});
