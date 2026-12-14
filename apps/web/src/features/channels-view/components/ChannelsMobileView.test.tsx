import type { ChannelEntity } from '@entity/types/entity';
import type { Notification } from '@entity/types/notification';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import { createMemo, createRoot, createSignal, For, type JSX } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { resolveChannelLabelMemberships } from '../core/smart-tags';
import type { ChannelsDataSource } from '../queries';

const mocks = vi.hoisted(() => ({
  pass: (props: { children?: JSX.Element }) => props.children,
  hydrate:
    vi.fn<
      typeof import('@queries/channel/notification-selection').hydrateChannelNotificationSelection
    >(),
  openSplit:
    vi.fn<
      typeof import('@app/features/next-soup/utils').openEntityInSplitFromUnifiedList
    >(),
  source: {
    withLocalOverrides: (notification: Notification) => notification,
    mutePreferences: () => new Map(),
  },
  handle: {},
  failure: vi.fn(),
  incomingCallIds: new Map<string, string>(),
  mentionCounts: new Map<string, number>(),
  unreadChannelIds: new Set(['one']),
}));
vi.mock('@app/components/list', () => ({ createListController: () => ({}) }));
vi.mock('@app/features/next-soup/actions', () => ({
  toEntityActionListState: () => ({}),
}));
vi.mock('@app/features/next-soup/utils', () => ({
  openEntityInSplitFromUnifiedList: mocks.openSplit,
}));
vi.mock('@app/features/soup', () => ({
  SoupEntityContextMenu: (props: { children?: JSX.Element }) => (
    <div>{props.children}</div>
  ),
}));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => true }));
vi.mock('@app/lib/debugSettings', () => ({
  DEBUG_SETTING_KEYS: {},
  useDebugSetting: () => () => false,
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => mocks.source,
}));
vi.mock('@components/app/mobile/PillTabs', () => ({
  PillTabs: () => <div role="tablist" />,
}));
vi.mock('@components/app/mobile/PullToRefresh', () => ({
  PullToRefresh: () => null,
}));
vi.mock('@components/app/split-layout/components/SplitHeader', () => ({
  SplitHeaderLeft: mocks.pass,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({ handle: mocks.handle }),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mocks.failure },
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('@entity', () => ({ Entity: { Icon: () => null } }));
vi.mock('@entity/composed/list-entity/shared', () => ({
  InboxDivider: () => <hr />,
}));
vi.mock(
  '@app/features/next-soup/soup-view/views/inbox/inbox-card-layouts',
  () => ({
    toInboxCardDisplayItem: (entity: ChannelEntity) => ({ entity }),
    ChannelCardLayout: (props: {
      item: { entity: ChannelEntity };
      onClick: (event: MouseEvent) => void;
      trailing?: JSX.Element;
      badge?: JSX.Element;
    }) => (
      <div data-testid={`row-${props.item.entity.id}`}>
        <button onClick={props.onClick}>{props.item.entity.name}</button>
        {props.trailing}
        {props.badge}
      </div>
    ),
  })
);
vi.mock('@queries/channel/notification-selection', () => ({
  hydrateChannelNotificationSelection: mocks.hydrate,
}));
vi.mock('@solid-primitives/resize-observer', () => ({
  createElementSize: () => ({ height: 0 }),
}));
vi.mock('@ui', () => ({
  Button: (props: { onClick?: () => void; children?: JSX.Element }) => (
    <button onClick={() => props.onClick?.()}>{props.children}</button>
  ),
  EmptyStatePanel: () => null,
  cn: (...classes: unknown[]) => classes.filter(Boolean).join(' '),
}));
vi.mock('virtua/solid', () => ({
  Virtualizer: (props: {
    data: ChannelEntity[];
    children: (channel: ChannelEntity, index: () => number) => JSX.Element;
  }) => <For each={props.data}>{props.children}</For>,
}));
vi.mock('./ChannelsEmptyState', () => ({ ChannelsEmptyState: () => null }));
vi.mock('@channel/Channel/channel-actions', () => ({
  CHANNEL_ACTION_VIEW_CONTEXT: {},
}));
vi.mock('./rail/ChannelRailItems', () => ({
  IncomingCallActions: (props: { callId?: string }) =>
    props.callId ? <button>Join {props.callId}</button> : null,
}));
vi.mock('./rail/hooks/useChannelCalls', () => ({
  useChannelCalls: () => ({}),
}));
vi.mock('./rail/hooks/useChannelRailActivity', () => ({
  useChannelRailActivity: () => ({
    unreadChannelIds: () => mocks.unreadChannelIds,
    unreadOrMentionedChannelIds: () =>
      new Set([...mocks.unreadChannelIds, ...mocks.mentionCounts.keys()]),
    callStatuses: () => new Map(),
    incomingCallIds: () => mocks.incomingCallIds,
    mentionCount: (channelId: string) =>
      mocks.mentionCounts.get(channelId) ?? 0,
  }),
}));

import { ChannelsMobileView } from './ChannelsMobileView';
import { channelsForMobileSection } from './rail/next/mobile/mobile-section-tabs';

const channel: ChannelEntity = {
  id: 'one',
  type: 'channel',
  name: 'One',
  ownerId: 'viewer',
  channelType: 'private',
  isParticipant: true,
  unreadNotifications: [
    { id: 'reply-notification', state: 'unseen', createdAt: '2026-01-01' },
  ],
};
const source: ChannelsDataSource = {
  items: () => [channel],
  isLoading: () => false,
  isFetching: () => false,
  error: () => undefined,
  hasMore: () => false,
  isLoadingMore: () => false,
  loadMore: async () => {},
  refresh: async () => {},
};

beforeEach(() => {
  vi.clearAllMocks();
  mocks.incomingCallIds = new Map();
  mocks.mentionCounts = new Map();
  mocks.unreadChannelIds = new Set(['one']);
  HTMLElement.prototype.scrollTo = vi.fn();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('mobile channel activation', () => {
  it('opens recent conversations immediately at latest with top-level read marking', async () => {
    render(() => (
      <ChannelsMobileView
        source={source}
        pinned={[]}
        searchQuery=""
        onClearSearch={() => {}}
      />
    ));

    expect(
      screen.getByRole('tree', { name: 'Recent conversations' })
    ).toBeTruthy();
    expect(screen.queryByRole('tablist')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'One' }));
    expect(mocks.hydrate).not.toHaveBeenCalled();
    expect(mocks.openSplit).toHaveBeenCalledOnce();
    expect(mocks.failure).not.toHaveBeenCalled();

    await waitFor(() =>
      expect(mocks.openSplit).toHaveBeenCalledExactlyOnceWith(channel, {
        splitHandle: mocks.handle,
        referredFrom: 'channels',
        notificationSource: mocks.source,
        channelNavigation: 'latest',
        channelReadScope: 'top-level',
      })
    );
  });

  it('opens both recent rows and pins in an admitted inline preview without creating a split', () => {
    const openPreview = vi.fn(() => true);
    const pinned = { ...channel, id: 'pinned', name: 'Pinned' };
    render(() => (
      <ChannelsMobileView
        source={source}
        pinned={[pinned]}
        searchQuery=""
        onClearSearch={() => {}}
        openPreview={openPreview}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'One' }));
    fireEvent.click(screen.getByRole('button', { name: 'Pinned' }));
    expect(openPreview).toHaveBeenNthCalledWith(1, channel);
    expect(openPreview).toHaveBeenNthCalledWith(2, pinned);
    expect(mocks.openSplit).not.toHaveBeenCalled();
    expect(mocks.hydrate).not.toHaveBeenCalled();
  });

  it('keeps explicit new-split activation available beside the inline preview', async () => {
    const openPreview = vi.fn(() => true);
    render(() => (
      <ChannelsMobileView
        source={source}
        pinned={[]}
        searchQuery=""
        onClearSearch={() => {}}
        openPreview={openPreview}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'One' }), {
      shiftKey: true,
    });
    await waitFor(() =>
      expect(mocks.openSplit).toHaveBeenCalledWith(
        channel,
        expect.objectContaining({ openInNewSplit: true })
      )
    );
    expect(openPreview).not.toHaveBeenCalled();
  });

  it('falls back to standalone navigation when the host cannot admit the preview', async () => {
    const openPreview = vi.fn(() => false);
    render(() => (
      <ChannelsMobileView
        source={source}
        pinned={[]}
        searchQuery=""
        onClearSearch={() => {}}
        openPreview={openPreview}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'One' }));
    await waitFor(() => expect(mocks.openSplit).toHaveBeenCalledOnce());
    expect(openPreview).toHaveBeenCalledWith(channel);
  });

  it('still reports a navigation failure while the list is mounted', async () => {
    const error = new Error('Navigation failed');
    mocks.openSplit.mockRejectedValueOnce(error);
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    try {
      render(() => (
        <ChannelsMobileView
          source={source}
          pinned={[]}
          searchQuery=""
          onClearSearch={() => {}}
        />
      ));
      expect(
        screen.getByRole('tree', { name: 'Recent conversations' })
      ).toBeTruthy();
      expect(screen.queryByRole('tablist')).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'One' }));
      await waitFor(() =>
        expect(mocks.failure).toHaveBeenCalledExactlyOnceWith(
          'Unable to open conversation. Please try again.'
        )
      );
      expect(log).toHaveBeenCalledWith('Failed to open conversation', error);
    } finally {
      log.mockRestore();
    }
  });
});

describe('mobile section hydration', () => {
  it('keeps resolved conversations usable while remaining members load', async () => {
    const [loading, setLoading] = createSignal(true);
    const sectionSource: ChannelsDataSource = {
      ...source,
      isLoading: loading,
      isFetching: loading,
    };
    render(() => (
      <ChannelsMobileView
        source={sectionSource}
        pinned={[]}
        searchQuery=""
        onClearSearch={() => {}}
      />
    ));

    const row = screen.getByRole('button', { name: 'One' });
    fireEvent.click(row);
    await waitFor(() => expect(mocks.openSplit).toHaveBeenCalledOnce());
    setLoading(false);
    setLoading(true);
    expect(screen.getByRole('button', { name: 'One' })).toBe(row);
  });
});

describe('mobile section discovery', () => {
  const empty: ChannelsDataSource = { ...source, items: () => [] };

  it('reports an empty list, which mounts no rows, with its end on screen', async () => {
    const onRowsOnScreen = vi.fn();
    render(() => (
      <ChannelsMobileView
        source={empty}
        pinned={[]}
        searchQuery=""
        onClearSearch={() => {}}
        onRowsOnScreen={onRowsOnScreen}
      />
    ));
    await waitFor(() =>
      expect(onRowsOnScreen).toHaveBeenCalledWith({ ids: [], start: 0, end: 0 })
    );
  });

  it('offers Load more under the rows and in place of the empty state while a source waits to be asked', () => {
    const [loadMore, setLoadMore] = createSignal<(() => void) | undefined>();
    const asked = vi.fn();
    const [items, setItems] = createSignal<ChannelEntity[]>([]);
    render(() => (
      <ChannelsMobileView
        source={{ ...source, items }}
        pinned={[]}
        searchQuery=""
        onClearSearch={() => {}}
        onLoadMore={loadMore()}
      />
    ));
    expect(screen.queryByRole('button', { name: 'Load more' })).toBeNull();

    setLoadMore(() => asked);
    fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
    expect(asked).toHaveBeenCalledOnce();

    setItems([channel]);
    expect(screen.getByRole('button', { name: 'One' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Load more' })).toBeTruthy();
    setLoadMore(undefined);
    expect(screen.queryByRole('button', { name: 'Load more' })).toBeNull();
  });
});

describe('mobile channel press feedback', () => {
  it('keeps the tapped row highlighted while navigation is pending and clears after it finishes', async () => {
    vi.useFakeTimers();
    const opened = Promise.withResolvers<void>();
    mocks.openSplit.mockReturnValueOnce(opened.promise);
    render(() => (
      <ChannelsMobileView
        source={source}
        pinned={[]}
        searchQuery=""
        onClearSearch={() => {}}
      />
    ));
    const button = screen.getByRole('button', { name: 'One' });
    const row = button.closest('[data-soup-entity]')!;
    fireEvent.click(button);
    expect(row.classList.contains('touch-highlight')).toBe(true);
    vi.advanceTimersByTime(600);
    expect(row.classList.contains('touch-highlight')).toBe(true);
    opened.resolve();
    await opened.promise;
    await vi.runAllTimersAsync();
    expect(row.classList.contains('touch-highlight')).toBe(false);
  });
});

describe('mobile section membership', () => {
  it('indexes 10,000 name matches among 20,000 channels once per membership change', () => {
    const channels = Array.from({ length: 20_000 }, (_, index) => ({
      ...channel,
      id: `channel-${index}`,
      name: `${index < 10_000 ? 'Matching' : 'Different'} ${index}`,
    }));
    const [matchedSection] = resolveChannelLabelMemberships(
      [
        {
          id: 'large-rule',
          name: 'Large rule',
          rule: { attribute: 'name', contains: 'matching' },
          channelIds: [],
          explicitChannelIds: [],
          channelCount: 0,
          sortOrder: 0,
          createdAt: '',
          updatedAt: '',
        },
      ],
      channels
    );
    expect(matchedSection.channelIds).toHaveLength(10_000);
    const [memberIds, setMemberIds] = createStore(matchedSection.channelIds);
    let memberReads = 0;
    const trackedIds = new Proxy(memberIds, {
      get(target, property, receiver) {
        if (typeof property === 'string' && /^\d+$/.test(property)) {
          memberReads += 1;
        }
        return Reflect.get(target, property, receiver);
      },
    });
    const label: ChannelLabel = {
      ...matchedSection,
      channelIds: trackedIds,
    };
    createRoot((dispose) => {
      try {
        const matches = createMemo(() =>
          channelsForMobileSection({
            tab: 'label:large-rule',
            channels,
            labels: [label],
          })
        );
        expect(matches()).toEqual(channels.slice(0, 10_000));
        expect(memberReads).toBeLessThanOrEqual(memberIds.length);

        channels[19_999].name = 'Matching renamed';
        const [renamedSection] = resolveChannelLabelMemberships(
          [matchedSection],
          channels
        );
        expect(renamedSection.channelIds).toHaveLength(10_001);
        memberReads = 0;
        setMemberIds(renamedSection.channelIds);
        expect(matches()).toEqual([
          ...channels.slice(0, 10_000),
          channels[19_999],
        ]);
        expect(memberReads).toBeLessThanOrEqual(memberIds.length);
      } finally {
        dispose();
      }
    });
  });
});

describe('mobile channel pins', () => {
  const pinnedChannel: ChannelEntity = {
    ...channel,
    id: 'two',
    name: 'Two',
  };
  const both: ChannelsDataSource = {
    ...source,
    items: () => [channel, pinnedChannel],
  };

  it('shows pinned conversations above the list instead of in it, and opens them', async () => {
    render(() => (
      <ChannelsMobileView
        source={both}
        pinned={[pinnedChannel]}
        searchQuery=""
        onClearSearch={() => {}}
      />
    ));

    const pins = screen.getByRole('group', { name: 'Pinned conversations' });
    expect(pins.textContent).toContain('Two');
    expect(screen.getAllByRole('button', { name: 'Two' })).toHaveLength(1);
    expect(screen.getByRole('button', { name: 'One' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Two' }));
    await waitFor(() =>
      expect(mocks.openSplit).toHaveBeenCalledExactlyOnceWith(
        pinnedChannel,
        expect.objectContaining({ referredFrom: 'channels' })
      )
    );
  });

  it('keeps a conversation whose only unread is a thread mention under Unread only', () => {
    mocks.mentionCounts = new Map([['two', 1]]);
    mocks.unreadChannelIds = new Set();
    render(() => (
      <ChannelsMobileView
        source={both}
        pinned={[]}
        searchQuery=""
        onClearSearch={() => {}}
        preferences={{ unreadOnly: true }}
      />
    ));

    expect(screen.queryByTestId('row-one')).toBeNull();
    expect(screen.getByTestId('row-two')).toBeTruthy();
  });

  it('counts unread mentions on list rows and pins, capped at the edge limit', () => {
    mocks.mentionCounts = new Map([
      ['one', 3],
      ['two', 10],
    ]);
    mocks.unreadChannelIds = new Set(['one', 'two']);
    render(() => (
      <ChannelsMobileView
        source={both}
        pinned={[pinnedChannel]}
        searchQuery=""
        onClearSearch={() => {}}
      />
    ));

    const row = screen.getByTestId('row-one');
    const rowCount = within(row).getByRole('img', {
      name: '3 unread mentions',
    });
    expect(rowCount.textContent).toBe('3');
    const pins = screen.getByRole('group', { name: 'Pinned conversations' });
    const pinCount = within(pins).getByRole('img', {
      name: 'More than 9 unread mentions',
    });
    expect(pinCount.textContent).toBe('9+');
    // A pin with mentions shows the count in place of its unread dot.
    expect(within(pins).queryByLabelText('Unread')).toBeNull();
  });

  it.each([false, true])(
    'keeps a ringing pinned conversation joinable with section tabs enabled: %s',
    (sectionsEnabled) => {
      mocks.incomingCallIds = new Map([['two', 'call-1']]);
      const allSource = {
        ...both,
        items: () =>
          sectionsEnabled
            ? channelsForMobileSection({
                tab: 'all',
                channels: both.items(),
                labels: [],
              })
            : both.items(),
      };
      render(() => (
        <ChannelsMobileView
          source={allSource}
          pinned={[pinnedChannel]}
          searchQuery=""
          onClearSearch={() => {}}
        />
      ));

      expect(
        screen.getByRole('group', { name: 'Pinned conversations' })
      ).toBeTruthy();
      expect(screen.getAllByRole('button', { name: 'Two' })).toHaveLength(2);
      expect(screen.getByRole('button', { name: 'Join call-1' })).toBeTruthy();
    }
  );

  it('lists pinned conversations normally while searching', () => {
    render(() => (
      <ChannelsMobileView
        source={both}
        pinned={[pinnedChannel]}
        searchQuery="t"
        onClearSearch={() => {}}
      />
    ));

    expect(
      screen.queryByRole('group', { name: 'Pinned conversations' })
    ).toBeNull();
    expect(screen.getByRole('button', { name: 'Two' })).toBeTruthy();
  });
});
