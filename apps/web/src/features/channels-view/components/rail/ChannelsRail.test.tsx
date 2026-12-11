import type { ListScrollHandle } from '@app/components/list';
import type { ChannelPreviewSelection } from '@app/features/next-soup/utils';
import type { ChannelEntity } from '@entity/types/entity';
import type { WithNotification } from '@entity/types/notification';
import type { ChannelIdWindow } from '@queries/channel/window';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, getOwner, type JSX, onCleanup } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ChannelsSources } from '../../queries';
import type { ChannelSectionKey, ChannelSectionPreferences } from '../../types';
import type {
  ChannelRailRow,
  ChannelsRailContext,
} from './ChannelsRailContext';

// Tracked by the mocked `queryAccountSession`, so a sign-in reaches what
// follows the session.
const [sessionChanges, setSessionChanges] = createSignal(0);
const signInAgain = () => {
  mocks.session += 1;
  setSessionChanges((changes) => changes + 1);
};

vi.mock('@core/context/channels', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/context/channels')>()),
  useChannelDirectory: () => ({
    channels: () => [],
    complete: () => true,
    lookup: () => ({ status: 'missing' }),
    readComplete: mocks.readComplete,
    failed: () => false,
    retry: () => {},
    recordView: () => {},
    viewsCurrent: () => true,
    removalsCurrent: () => true,
  }),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => mocks.userId,
}));
vi.mock('@queries/team/roster', () => ({
  useTeammateIds: () => () => mocks.teamMemberIds,
}));
vi.mock('@queries/auth/account-scope', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/auth/account-scope')>()),
  queryAccountSession: () => {
    // Read through a signal, as the real one is.
    sessionChanges();
    return mocks.session;
  },
}));
const mocks = vi.hoisted(() => ({
  teamMemberIds: new Set<string>() as ReadonlySet<string>,
  collapsedDirectMessageGroups: [] as ('team' | 'external')[],
  session: 0,
  fetchChannel: vi.fn<(id: string) => Promise<ChannelEntity>>(),
  bulkPreferences: vi.fn(),
  createSection: vi.fn(),
  updateSection: vi.fn(),
  confirmDialog: vi.fn(),
  promptSection:
    vi.fn<typeof import('./next/SectionDialog')['promptSection']>(),
  favoriteId: undefined as string | undefined,
  favorites: [] as Favorite[],
  referencedChannels: [] as ChannelEntity[],
  setReferencedChannels: (_channels: ChannelEntity[]) => {},
  referenceWindow: undefined as (() => ChannelIdWindow) | undefined,
  rail: undefined as ChannelsRailContext | undefined,
  pool: [] as ChannelEntity[],
  labels: [] as ChannelLabel[],
  flags: [] as string[],
  pendingReferenceIds: [] as string[],
  failedReferenceIds: [] as string[],
  unavailableReferenceIds: [] as string[],
  setUnavailableReferenceIds: (_ids: string[]) => {},
  sectionsEnabled: true,
  unreadRows: [] as ChannelEntity[],
  unreadListsEvery: undefined as (() => boolean) | undefined,
  unreadReadsMore: undefined as (() => boolean) | undefined,
  closedGroups: [] as string[],
  collapsedLabels: [] as string[],
  sectionPreferences: {} as Partial<
    Record<ChannelSectionKey, ChannelSectionPreferences>
  >,
  actualRows: (): ChannelRailRow[] => [],
  activityChannels: (): readonly ChannelEntity[] => [],
  additionalActivityChannels: (): readonly ChannelEntity[] => [],
  readComplete:
    vi.fn<(signal?: AbortSignal) => Promise<readonly { id: string }[]>>(),
  hydrate:
    vi.fn<
      (
        channel: ChannelEntity
      ) =>
        | WithNotification<ChannelEntity>
        | Promise<WithNotification<ChannelEntity>>
    >(),
  markRead: vi.fn(),
  markChannelsAsRead: vi.fn(async () => {}),
  navigate: vi.fn(async () => {}),
  openSplit: vi.fn(async () => {}),
  select: vi.fn((_channel: ChannelPreviewSelection) => true),
  selected: undefined as ChannelPreviewSelection | undefined,
  userId: 'viewer',
  source: {
    muteEntity:
      vi.fn<(entity: { type: string; id: string }) => Promise<void>>(),
    unmuteEntity:
      vi.fn<(entity: { type: string; id: string }) => Promise<void>>(),
  },
  snooze: vi.fn(),
  success: vi.fn(),
  activate: (
    _event?: MouseEvent,
    _reason: 'pointer' | 'keyboard' = 'pointer'
  ) => {},
  row: undefined as ChannelEntity | undefined,
  failure: vi.fn(),
  prefetch: vi.fn(),
  tab: 'browse' as 'browse' | 'threads',
  scrollBrowse: vi.fn(),
  scroll: (_index: number) => {},
  focusedRow: undefined as ChannelRailRow | undefined,
  listRows: undefined as ChannelRailRow[] | undefined,
  focusSet: vi.fn(),
  onNavigate: (_event: { result?: { item: ChannelRailRow } }) => {},
  focusRailRow: (_channelId: string): boolean => false,
  shell: {
    collapsed: false,
    canCollapse: true,
    expand: vi.fn(),
    fillsShell: false,
  },
  hotkeys: new Map<string, () => unknown>(),
  realRenderer: false,
  optionMounts: 0,
}));
vi.mock('@app/components/list', () => ({
  createListController: (options: {
    items: () => ChannelRailRow[];
    onActivate: (event: {
      item: ChannelRailRow;
      metadata?: { event: MouseEvent };
      reason: 'pointer' | 'keyboard';
    }) => void;
  }) => {
    mocks.actualRows = options.items;
    mocks.activate = (event, reason = 'pointer') =>
      options.onActivate({
        item: mocks.favoriteId
          ? {
              kind: 'favorite',
              id: `favorite:channel:${mocks.favoriteId}`,
              group: 'favorites',
              favorite: {
                entityType: 'channel',
                entityId: mocks.favoriteId,
                createdAt: '2026-01-01',
                sortOrder: 0,
              },
            }
          : {
              kind: 'conversation',
              id: 'channel:one',
              scope: 'channels',
              localIndex: 0,
              channel: mocks.row!,
            },
        metadata: event ? { event } : undefined,
        reason,
      });
    const items = () => mocks.listRows ?? options.items();

    return {
      items: { at: (index: number) => items()[index], all: items },
      activate: {
        key: (
          id: string,
          activation: {
            metadata: { event: MouseEvent };
            reason: 'pointer' | 'keyboard';
          }
        ) => {
          const item = items().find((row) => row.id === id);
          if (item)
            options.onActivate({
              item,
              metadata: activation.metadata,
              reason: activation.reason,
            });
        },
      },
      focus: {
        item: () => mocks.focusedRow,
        key: () => undefined,
        set: (id: string, options: { reason: string }) => {
          mocks.focusSet(id, options);
          const index = items().findIndex((row) => row.id === id);
          return index < 0 ? undefined : { index };
        },
      },
    };
  },
  listOwnedSlotName: (name: string) => name,
  useListInteractions: (options: {
    scrollHandle: () => ListScrollHandle;
    navigation: {
      onNavigate: (event: { result?: { item: ChannelRailRow } }) => void;
    };
  }) => {
    mocks.scroll = (index) => options.scrollHandle().scrollToIndex(index);
    mocks.onNavigate = options.navigation.onNavigate;
  },
}));
vi.mock('@app/components/view-shell', async () => ({
  CollapsibleSection: (
    await import('@app/components/view-shell/CollapsibleSection')
  ).CollapsibleSection,
  ViewSidebar: {
    Header: (props: { children: JSX.Element }) => <div>{props.children}</div>,
    Primary: (props: { children: JSX.Element }) => <div>{props.children}</div>,
    Toolbar: (props: { children: JSX.Element }) => <div>{props.children}</div>,
    Content: (props: { children: JSX.Element }) => <div>{props.children}</div>,
    Control: (props: { children: JSX.Element }) => (
      <button>{props.children}</button>
    ),
    CloseButton: () => null,
    Title: (props: { children: JSX.Element }) => <span>{props.children}</span>,
  },
  SearchBar: () => null,
  useViewControlHotkeys: vi.fn(),
  useViewTabHotkeys: vi.fn(),
  useViewShell: () => ({
    aside: {
      fillsShell: () => mocks.shell.fillsShell,
      isCollapsed: () => mocks.shell.collapsed,
      canCollapse: () => mocks.shell.canCollapse,
      expand: mocks.shell.expand,
    },
  }),
}));
vi.mock('@app/features/next-soup/utils', () => ({
  channelPreviewSelection: (
    id: string,
    options?: {
      target?: { kind: string; messageId?: string; threadId?: string };
    }
  ) => ({
    type: 'channel',
    id,
    ...(options?.target?.kind === 'message'
      ? {
          target: {
            messageId: options.target.messageId,
            threadId: options.target.threadId,
          },
        }
      : {}),
  }),
  getChannelEntityTarget: () => ({ kind: 'latest' }),
  markChannelNotificationsSeenOnOpen: mocks.markRead,
  navigateChannelEntityToTarget: mocks.navigate,
  openEntityInSplitFromUnifiedList: mocks.openSplit,
}));
vi.mock('@app/features/soup/entity-notifications', () => ({
  withEntityNotifications: (channel: ChannelEntity) => channel,
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: (flag: { key: string }) => () => ({
    enabled: mocks.flags.includes(flag.key),
  }),
}));
vi.mock('@app/util/favorites', () => ({ favoriteSplitContent: vi.fn() }));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => mocks.source,
  useGlobalBlockOrchestrator: () => ({}),
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: mocks.openSplit }),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({ isPanelActive: () => true }),
  withSplitPanelOwner: (_name: string, run: () => unknown) => run(),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mocks.failure, success: mocks.success },
}));
vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/featureFlags')>()),
  enableChannelTags: { key: 'enable-channel-tags' },
}));
vi.mock('@channel/queries/prefetch-channel-target', () => ({
  prefetchLatestChannelMessages: mocks.prefetch,
}));
vi.mock('@core/hotkey/hotkeys', () => ({
  createHotkeyGroup: () => ({ dispose: vi.fn() }),
  registerHotkey: (options: {
    hotkey: string;
    keyDownHandler: () => unknown;
  }) => {
    mocks.hotkeys.set(options.hotkey, options.keyDownHandler);
    return { withGroup: vi.fn() };
  },
}));
vi.mock('@entity', () => ({
  isChannelEntity: (entity: { type: string }) => entity.type === 'channel',
}));
vi.mock('@entity/utils/notification', () => ({
  notificationIsRead: (notification: { state: string }) =>
    notification.state !== 'unseen',
}));
vi.mock('@notifications/notification-helpers', () => ({
  markChannelsAsRead: mocks.markChannelsAsRead,
}));
vi.mock('@notifications/SnoozeNotificationsDialog', () => ({
  openSnoozeNotifications: mocks.snooze,
}));
vi.mock('@queries/channel/notification-selection', () => ({
  hydrateChannelNotificationSelection: mocks.hydrate,
}));
vi.mock('@queries/channel/selection-by-id', () => ({
  fetchChannelSelectionById: mocks.fetchChannel,
}));
vi.mock(
  '@notifications/primitives/create-channel-notification-settings',
  () => ({
    createChannelNotificationSettings: () => ({ enabled: () => false }),
  })
);
vi.mock('@queries/notification/unsubscribes', () => ({
  useBulkNotificationPreferencesMutation: () => ({
    mutateAsync: mocks.bulkPreferences,
  }),
}));
vi.mock('@queries/channel-labels/channel-labels', () => ({
  useChannelLabelsQuery: (scope?: string) => {
    if (mocks.labels.length === 0) return { isSuccess: false };
    const labels = scope === 'personal' ? [] : mocks.labels;
    return { isPending: false, data: { teamId: 'team', labels } };
  },
  useCreateChannelLabelMutation: () => ({ mutateAsync: mocks.createSection }),
  useDeleteChannelLabelMutation: () => ({}),
  useRenameChannelLabelMutation: () => ({ mutateAsync: mocks.updateSection }),
  useSetChannelLabelMutation: () => ({}),
}));
vi.mock('@queries/favorites/favorites', () => ({
  useFavoritesData: () => () => ({ favorites: mocks.favorites }),
  useReorderFavoritesMutation: () => ({ mutateAsync: vi.fn() }),
}));
vi.mock('@queries/soup/search', () => ({
  useSearchSoupQuery: () => ({ isSuccess: false }),
}));
vi.mock('@thisbeyond/solid-dnd', () => ({
  createDroppable: () => ({ ref: () => {}, isActiveDroppable: false }),
  useDragDropContext: () => undefined,
}));
vi.mock('@ui', async () => ({
  cn: (await import('@ui/utils/classname')).cn,
  Button: (await import('@ui/components/Button')).Button,
  confirmDialog: mocks.confirmDialog,
  Tabs: () => null,
  Hotkey: () => null,
  EmptyStatePanel: () => null,
  Tooltip: () => null,
  // The legacy rail's sections scroll inside this.
  Scroll: (props: {
    scrollRef: (element: HTMLDivElement) => void;
    children: JSX.Element;
  }) => <div ref={props.scrollRef}>{props.children}</div>,
}));
vi.mock('@app/features/routine-suggestions/routine-suggestions', () => ({
  SidebarRoutineSuggestions: () => null,
}));
vi.mock('./ChannelFavoriteRows', () => ({
  ChannelFavoritesSection: () => null,
}));
vi.mock('./ChannelSortDropdown', () => ({ ChannelSortDropdown: () => null }));
vi.mock('./ChannelLabelRows', () => ({
  ChannelLabelRow: () => null,
  ChannelsCreateMenu: () => null,
}));
vi.mock('../../channels-view-context', () => ({
  useChannelsView: () => ({
    state: {
      tab: 'browse',
      expandedGroups: {
        get favorites() {
          return !mocks.closedGroups.includes('favorites');
        },
        get channels() {
          return !mocks.closedGroups.includes('channels');
        },
        get team_channels() {
          return !mocks.closedGroups.includes('team_channels');
        },
        get direct_messages() {
          return !mocks.closedGroups.includes('direct_messages');
        },
      },
      get collapsedLabels() {
        return mocks.collapsedLabels;
      },
      get collapsedDirectMessageGroups() {
        return mocks.collapsedDirectMessageGroups;
      },
      sectionPreferences: mocks.sectionPreferences,
      sortBy: {
        channels: 'viewed_at',
        team_channels: 'viewed_at',
        direct_messages: 'viewed_at',
        threads: 'viewed_at',
      },
    },
    tab: () => mocks.tab,
    sectionsEnabled: () => mocks.sectionsEnabled,
    threadsEnabled: () => false,
    selectedChannel: () => mocks.selected,
    setSelectedChannel: mocks.select,
    registerRailRowFocus: (focus: (channelId: string) => boolean) => {
      mocks.focusRailRow = focus;
    },
  }),
}));
vi.mock('../../queries', () => ({
  channelGroupIds: (
    _group: unknown,
    _excluded: unknown,
    channels: readonly { id: string }[]
  ) => channels.map(({ id }) => id),
  deduplicateChannels: (collections: ChannelEntity[][]) => [
    ...new Map(
      collections.flat().map((channel) => [channel.id, channel])
    ).values(),
  ],
}));
// The real window builder, over a lookup that returns what a test resolved.
vi.mock('@queries/channel/window', async (importOriginal) => {
  const { createSignal } = await import('solid-js');
  return {
    ...(await importOriginal<typeof import('@queries/channel/window')>()),
    useChannelWindow: (window: () => ChannelIdWindow) => {
      const [channels, setChannels] = createSignal(mocks.referencedChannels);
      mocks.setReferencedChannels = setChannels;
      const [unavailable, setUnavailable] = createSignal(
        mocks.unavailableReferenceIds
      );
      mocks.setUnavailableReferenceIds = setUnavailable;
      mocks.referenceWindow = window;
      return {
        channels,
        retained: () => [],
        pendingIds: () => new Set(mocks.pendingReferenceIds),
        failedIds: () => new Set(mocks.failedReferenceIds),
        unavailableIds: () => new Set(unavailable()),
        error: () => undefined,
        isLoading: () => false,
        retry: async () => {},
      };
    },
  };
});
vi.mock('@queries/channel/by-ids', () => ({
  useChannelsByIdsQuery: () => ({ isEnabled: false }),
}));
vi.mock('./next/SectionDialog', () => ({ promptSection: mocks.promptSection }));
vi.mock('./ChannelLabelNameDialog', () => ({
  promptLabelName: vi.fn(),
}));
vi.mock('./SmartTagDialog', () => ({ promptSmartTag: vi.fn() }));
vi.mock('./ExpandedChannelsRail', async (importOriginal) => {
  const { ExpandedChannelsRail: RealRenderer } =
    await importOriginal<typeof import('./ExpandedChannelsRail')>();
  const { useChannelsRail } = await import('./ChannelsRailContext');
  return {
    ExpandedChannelsRail: (props: Parameters<typeof RealRenderer>[0]) => {
      mocks.rail = useChannelsRail();
      return mocks.realRenderer ? <RealRenderer {...props} /> : null;
    },
  };
});
vi.mock('./hooks/useChannelCalls', () => ({ useChannelCalls: () => ({}) }));
vi.mock('./hooks/useChannelRailActivity', () => ({
  useChannelRailActivity: (
    channels: () => readonly ChannelEntity[],
    _calls: unknown,
    additionalChannels: () => readonly ChannelEntity[] = () => []
  ) => {
    mocks.activityChannels = channels;
    mocks.additionalActivityChannels = additionalChannels;
    return {
      targetChannelId: () => undefined,
      targetLabel: () => undefined,
      unreadCount: () => 0,
      unreadChannelIds: () =>
        new Set(
          channels()
            .filter((channel) =>
              channel.unreadNotifications?.some(
                (notification) => notification.state === 'unseen'
              )
            )
            .map((channel) => channel.id)
        ),
      unreadOrMentionedChannelIds: () =>
        new Set(
          channels()
            .filter(
              (channel) =>
                channel.unreadNotifications?.some(
                  (notification) => notification.state === 'unseen'
                ) || (channel.unreadMentions?.length ?? 0) > 0
            )
            .map((channel) => channel.id)
        ),
    };
  },
}));
vi.mock('./next/collapsed-unread-channels', () => ({
  useCollapsedUnreadChannels: (
    enabled: () => boolean,
    listsEvery: () => boolean,
    readsMore: () => boolean
  ) => {
    mocks.unreadListsEvery = listsEvery;
    mocks.unreadReadsMore = readsMore;
    return () => (enabled() ? mocks.unreadRows : []);
  },
}));
vi.mock('./next/ExpandedChannelsRail', async (importOriginal) => {
  const { ExpandedChannelsRail: RealRenderer } =
    await importOriginal<typeof import('./next/ExpandedChannelsRail')>();
  const { useChannelsRail } = await import('./ChannelsRailContext');
  return {
    ExpandedChannelsRail: (props: Parameters<typeof RealRenderer>[0]) => {
      if (mocks.realRenderer) {
        return <RealRenderer {...props} />;
      }
      const rail = useChannelsRail();
      mocks.rail = rail;
      onCleanup(
        rail.registerBrowseScrollHandle({ scrollToIndex: mocks.scrollBrowse })
      );
      return (
        <div ref={rail.registerRootRef} tabIndex={-1} data-testid="rail">
          <button
            onPointerDown={(event) => rail.prefetchRow('channel:one', event)}
            onClick={(event) => mocks.activate(event)}
          >
            Open conversation
          </button>
        </div>
      );
    },
  };
});

vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({}),
  useUserTeamsQuery: () => ({}),
}));
vi.mock('@ui/components/Tour', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@ui/components/Tour')>()),
  tourTarget: () => () => {},
}));
vi.mock('./next/ChannelFavoriteRow', () => ({
  ChannelFavoriteRow: () => null,
}));
vi.mock('./next/ChannelSectionEmptyState', () => ({
  ChannelSectionEmptyState: () => null,
}));
vi.mock('./next/ChannelLabelRows', () => ({
  ChannelLabelEmptyState: () => null,
  ChannelLabelRow: () => null,
}));
// Keep the section layout and virtualizer real; isolate unrelated menus and decoration.
vi.mock('./next/ResizableRailSection', () => ({
  ResizableRailSection: (props: {
    header: JSX.Element;
    children: JSX.Element;
    rootRef: (element: HTMLDivElement) => void;
    scrollRef: (element: HTMLDivElement) => void;
  }) => (
    <div ref={props.rootRef}>
      {props.header}
      <div ref={props.scrollRef}>{props.children}</div>
    </div>
  ),
}));
vi.mock('./next/ChannelSectionDropZone', () => ({
  ChannelSectionDropZone: (props: { children: JSX.Element }) => (
    <div>{props.children}</div>
  ),
}));
vi.mock('./next/ChannelSectionHeading', () => ({
  ChannelSectionHeading: () => <div />,
  DraggableChannelSectionHeading: (props: { children: JSX.Element }) => (
    <div>{props.children}</div>
  ),
}));
vi.mock('./next/ChannelSectionMenu', () => ({
  ChannelSectionContextMenu: (props: { children: JSX.Element }) => (
    <div>{props.children}</div>
  ),
  ChannelSectionDropdown: () => null,
}));
vi.mock('./ChannelOption', async () => {
  const { useChannelsRail } = await import('./ChannelsRailContext');
  return {
    ChannelOption: (props: {
      channel: ChannelEntity;
      rowId: ChannelRailRow['id'];
    }) => {
      const rail = useChannelsRail();
      mocks.optionMounts += 1;
      return (
        <button
          type="button"
          onPointerDown={(event) => rail.prefetchRow(props.rowId, event)}
          onClick={(event) => rail.activateRow(props.rowId, event)}
        >
          {props.channel.name}
        </button>
      );
    },
  };
});
vi.mock('@app/components/drag-drop/create-drag-auto-scroll', () => ({
  createDragAutoScroll: () => {},
}));
vi.mock('@app/components/drag-drop/create-layout-animation', () => ({
  createLayoutAnimation: () => ({
    cancel: () => {},
    beginHover: () => () => {},
  }),
}));
vi.mock('@core/util/createScrollTopFade', () => ({
  createScrollTopFade: () => {},
}));
vi.mock('../../live-calls-sidebar', () => ({
  ChannelsLiveCallsSidebar: () => <section aria-label="Live calls" />,
}));
vi.mock('@app/features/slack-import/slack-import-sidebar', () => ({
  SlackImportSidebar: () => null,
}));
vi.mock('../ConversationsCreateMenu', () => ({
  ConversationsCreateMenu: () => null,
}));

import { ChannelsRail } from './ChannelsRail';
import { useChannelLabelActions } from './hooks/useChannelLabelActions';
import { useChannelSectionNotifications } from './hooks/useChannelSectionNotifications';

const channel: ChannelEntity = {
  id: 'one',
  type: 'channel',
  name: 'One',
  ownerId: 'owner',
  channelType: 'private',
  isParticipant: true,
  unreadNotifications: [
    { id: 'witness', state: 'unseen', createdAt: '2026-01-01' },
  ],
};
const hydrated: WithNotification<ChannelEntity> = {
  ...channel,
  unreadNotifications: undefined,
  notifications: () => [],
};
const source = {
  items: () => [mocks.row ?? channel],
  isLoading: () => false,
  isFetching: () => false,
  error: () => undefined,
  hasMore: () => false,
  isLoadingMore: () => false,
  loadMore: async () => {},
  refresh: async () => {},
};
const sources: ChannelsSources = {
  team_channels: { ...source, items: () => [] },
  channels: source,
  direct_messages: source,
  recents: source,
  search: source,
  threads: source,
};
const mount = () =>
  render(() => (
    <ChannelsRail
      localChannels={() => mocks.pool}
      sources={sources}
      searchQuery=""
      onSearchQueryChange={() => {}}
      searchOpen={false}
      onSearchOpenChange={() => {}}
    />
  ));

beforeEach(() => {
  vi.clearAllMocks();
  mocks.realRenderer = false;
  mocks.focusedRow = undefined;
  mocks.favorites = [];
  mocks.referencedChannels = [];
  mocks.referenceWindow = undefined;
  mocks.rail = undefined;
  mocks.pool = [];
  mocks.labels = [];
  mocks.flags = [];
  mocks.pendingReferenceIds = [];
  mocks.failedReferenceIds = [];
  mocks.unavailableReferenceIds = [];
  mocks.sectionsEnabled = true;
  mocks.unreadRows = [];
  mocks.closedGroups = [];
  mocks.collapsedLabels = [];
  mocks.teamMemberIds = new Set();
  mocks.collapsedDirectMessageGroups = [];
  mocks.sectionPreferences = {};
  mocks.listRows = undefined;
  mocks.hotkeys.clear();
  mocks.session = 0;
  mocks.userId = 'viewer';
  mocks.source.muteEntity.mockResolvedValue(undefined);
  mocks.source.unmuteEntity.mockResolvedValue(undefined);
  mocks.bulkPreferences.mockImplementation(
    async (args: {
      items: { item_type: string; item_id: string }[];
      muted: boolean;
    }) => {
      const results = await Promise.allSettled(
        args.items.map((item) => {
          const entity = { type: item.item_type, id: item.item_id };
          return args.muted
            ? mocks.source.muteEntity(entity)
            : mocks.source.unmuteEntity(entity);
        })
      );
      return {
        succeeded: args.items.filter(
          (_, index) => results[index].status === 'fulfilled'
        ),
        failed: args.items.filter(
          (_, index) => results[index].status === 'rejected'
        ),
      };
    }
  );
  mocks.readComplete.mockReset();
  mocks.readComplete.mockResolvedValue([{ id: 'one' }, { id: 'unloaded' }]);
  mocks.row = channel;
  mocks.favoriteId = undefined;
  mocks.tab = 'browse';
  mocks.selected = { type: 'channel', id: channel.id };
  mocks.select.mockReturnValue(true);
  mocks.hydrate.mockReturnValue(hydrated);
  mocks.shell.collapsed = false;
  mocks.shell.fillsShell = false;
  mocks.shell.canCollapse = true;
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  vi.restoreAllMocks();
  delete document.documentElement.dataset.modality;
});

it.each([false, true])(
  'mounts live calls before conversation sections with sections enabled: %s',
  (enabled) => {
    mocks.sectionsEnabled = enabled;
    mocks.realRenderer = true;
    mocks.closedGroups = ['team_channels', 'channels', 'direct_messages'];
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    mount();

    const liveCalls = screen.getByRole('region', { name: 'Live calls' });
    const conversations = screen.getByRole('tree');
    expect(
      liveCalls.compareDocumentPosition(conversations) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(conversations.contains(liveCalls)).toBe(false);
  }
);
describe('favorite metadata hydration', () => {
  it.each(['pending', 'missing', 'failed', 'read'] as const)(
    'does not promise extra favorite rows while metadata is %s',
    (state) => {
      mocks.favorites = [
        {
          entityId: 'outside-page',
          entityType: 'channel',
          createdAt: '2026-01-01',
          sortOrder: 0,
        },
      ];
      if (state === 'pending') mocks.pendingReferenceIds = ['outside-page'];
      if (state === 'failed') mocks.failedReferenceIds = ['outside-page'];
      if (state === 'missing') mocks.unavailableReferenceIds = ['outside-page'];
      if (state === 'read') {
        mocks.referencedChannels = [
          { ...channel, id: 'outside-page', unreadNotifications: [] },
        ];
        mocks.sectionPreferences = { favorites: { unreadOnly: true } };
      }
      mount();
      const rows = mocks.actualRows();
      expect(
        rows.some(
          (row) =>
            row.kind === 'reference-status' &&
            row.group === 'favorites' &&
            row.state === 'loading'
        )
      ).toBe(false);
      const favorites = rows.filter((row) => row.kind === 'favorite');
      expect(favorites).toHaveLength(
        state === 'missing' || state === 'read' ? 0 : 1
      );
      expect(
        rows.some(
          (row) =>
            row.kind === 'reference-status' &&
            row.group === 'favorites' &&
            row.state === 'error'
        )
      ).toBe(state === 'failed');
    }
  );
});

describe('bounded reference window', () => {
  const windowIds = () =>
    (mocks.referenceWindow?.().chunks ?? []).flatMap((chunk) => chunk.ids);
  const numbered = (prefix: string, count: number) =>
    Array.from(
      { length: count },
      (_, index) => `${prefix}-${String(index).padStart(3, '0')}`
    );
  const favoritesOf = (ids: readonly string[]): Favorite[] =>
    ids.map((entityId, sortOrder) => ({
      entityId,
      entityType: 'channel',
      createdAt: '2026-01-01',
      sortOrder,
    }));
  const joined = (id: string): ChannelEntity => ({
    ...channel,
    id,
    name: id,
    unreadNotifications: [],
  });

  it('fetches only the blocks of favorites on screen, and nothing once they leave', () => {
    const ids = numbered('fav', 60);
    mocks.favorites = favoritesOf(ids);
    mount();
    expect(windowIds()).toEqual([]);

    mocks.rail!.reportSectionRange('favorites', { start: 0, end: 10 });
    expect(windowIds()).toEqual(ids.slice(0, 25));

    mocks.rail!.reportSectionRange('favorites', { start: 30, end: 40 });
    expect(windowIds()).toEqual(ids.slice(25, 50));

    mocks.rail!.reportSectionRange('favorites', undefined);
    expect(windowIds()).toEqual([]);
  });

  it('skips rows a loaded list already holds', () => {
    const ids = numbered('fav', 10);
    mocks.favorites = favoritesOf(['one', ...ids]);
    mount();
    mocks.rail!.reportSectionRange('favorites', { start: 0, end: 11 });
    expect(windowIds()).toEqual(ids);
  });

  it('discovers an open section’s unknown members while its loading row is on screen', () => {
    const ids = numbered('member', 60);
    mocks.flags = ['enable-channel-tags'];
    mocks.labels = [
      {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: ids,
        channelCount: ids.length,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];
    mount();
    expect(windowIds()).toEqual([]);

    mocks.rail!.reportSectionRange('label:section', { start: 0, end: 10 });
    expect(windowIds()).toEqual(ids.slice(0, 25));

    // Found members push the loading row below what the section shows.
    mocks.setReferencedChannels(
      ids.slice(0, 25).map((id) => ({ ...joined(id), channelType: 'team' }))
    );
    const keys = () =>
      (mocks.referenceWindow?.().chunks ?? []).map((chunk) => chunk.key);
    expect(keys().some((key) => key.startsWith('unknown:'))).toBe(false);
    expect(new Set(windowIds())).toEqual(new Set(ids.slice(0, 25)));

    // Scrolled down to the loading row, the next members are looked up.
    mocks.rail!.reportSectionRange('label:section', { start: 20, end: 30 });
    const unknown = mocks
      .referenceWindow?.()
      .chunks.find((chunk) => chunk.key.startsWith('unknown:'));
    expect(unknown?.ids).toEqual(ids.slice(25, 50));
  });

  it('looks up a loading row’s members before rows that already show a record', () => {
    const favorites = numbered('fav', 300);
    const members = numbered('member', 60);
    mocks.flags = ['enable-channel-tags'];
    mocks.favorites = favoritesOf(favorites);
    mocks.labels = [
      {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: members,
        channelCount: members.length,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];
    mount();
    mocks.rail!.reportSectionRange('favorites', { start: 0, end: 300 });
    mocks.rail!.reportSectionRange('label:section', { start: 0, end: 10 });

    const window = mocks.referenceWindow!();
    expect(window.chunks[0]).toEqual({
      key: 'unknown:section:0',
      ids: members.slice(0, 25),
    });
    expect(window.size).toBe(200);
  });

  it('keeps the rows discovery found after the window forgets their records', () => {
    const ids = numbered('member', 60);
    const team = (id: string): ChannelEntity => ({
      ...joined(id),
      channelType: 'team',
    });
    mocks.flags = ['enable-channel-tags'];
    mocks.labels = [
      {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: ids,
        channelCount: ids.length,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];
    mount();
    const rowIds = () =>
      mocks
        .actualRows()
        .flatMap((row) =>
          row.kind === 'conversation' && ids.includes(row.channel.id)
            ? [row.channel.id]
            : []
        );
    mocks.rail!.reportSectionRange('label:section', { start: 0, end: 10 });
    mocks.setReferencedChannels(ids.slice(0, 25).map(team));
    mocks.rail!.reportSectionRange('label:section', { start: 20, end: 30 });
    // The window now holds only the next batch, and retains nothing.
    mocks.setReferencedChannels(ids.slice(25, 50).map(team));
    expect(rowIds()).toEqual(ids.slice(0, 50));
  });

  it('walks past members no lookup found, never asks for them again, and waits for Load more', () => {
    const ids = numbered('gone', 300);
    mocks.flags = ['enable-channel-tags'];
    mocks.labels = [
      {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: ids,
        channelCount: ids.length,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];
    mount();
    mocks.rail!.reportSectionRange('label:section', { start: 0, end: 10 });
    const asked: string[][] = [];
    const discovered = () =>
      mocks
        .referenceWindow?.()
        .chunks.filter((chunk) => chunk.key.startsWith('unknown:'))
        .flatMap((chunk) => chunk.ids) ?? [];
    const status = () =>
      mocks.actualRows().find((row) => row.kind === 'reference-status')?.state;
    // Each lookup answers without its members; the window then forgets all
    // but the last 25 misses, as its bounded retention would.
    for (let step = 0; step < 20 && discovered().length > 0; step += 1) {
      const batch = discovered();
      asked.push(batch);
      mocks.setUnavailableReferenceIds(batch);
    }
    expect(asked).toHaveLength(4);
    expect(new Set(asked.flat()).size).toBe(100);
    expect(asked.flat()).toEqual(ids.slice(0, 100));
    expect(status()).toBe('more');

    mocks.rail!.discoverMoreReferencedChannels('label:section');
    expect(status()).toBe('loading');
    expect(discovered()).toEqual(ids.slice(100, 125));
  });

  it('discovers nothing in an Unread only section', () => {
    const ids = numbered('member', 60);
    mocks.flags = ['enable-channel-tags'];
    mocks.sectionPreferences = { 'label:section': { unreadOnly: true } };
    mocks.labels = [
      {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: ids,
        channelCount: ids.length,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];
    mount();
    mocks.rail!.reportSectionRange('label:section', { start: 0, end: 10 });
    expect(windowIds()).toEqual([]);
    expect(
      mocks.actualRows().some((row) => row.kind === 'reference-status')
    ).toBe(false);
  });

  it('bounds the original rail to the references the directory lacks', () => {
    mocks.sectionsEnabled = false;
    const ids = numbered('fav', 250);
    mocks.favorites = favoritesOf(ids);
    mocks.pool = ids.slice(0, 30).map(joined);
    mount();
    const window = mocks.referenceWindow!();
    expect(windowIds()).toEqual(ids.slice(30, 230));
    expect(window.dropped).toBe(20);
  });

  it("looks up nothing for the original rail's collapsed favorites and labels", () => {
    mocks.sectionsEnabled = false;
    mocks.flags = ['enable-channel-tags'];
    mocks.favorites = favoritesOf(numbered('fav', 30));
    const members = numbered('member', 40);
    mocks.labels = [
      {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: members,
        channelCount: members.length,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];
    mocks.closedGroups = ['favorites'];
    mocks.collapsedLabels = ['section'];
    mount();
    expect(windowIds()).toEqual([]);
  });

  it("looks up an open original-rail label's members while favorites stay collapsed", () => {
    mocks.sectionsEnabled = false;
    mocks.flags = ['enable-channel-tags'];
    mocks.favorites = favoritesOf(numbered('fav', 30));
    const members = numbered('member', 40);
    mocks.labels = [
      {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: members,
        channelCount: members.length,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];
    mocks.closedGroups = ['favorites'];
    mount();
    expect(windowIds()).toEqual([]);
    // The label's heading is on screen.
    mocks.rail!.reportSectionRange('team_channels', { start: 0, end: 1 });
    expect(windowIds()).toEqual(members);
  });

  it('looks up only the original-rail labels with a row on screen', () => {
    mocks.sectionsEnabled = false;
    mocks.flags = ['enable-channel-tags'];
    const first = numbered('first', 30);
    const second = numbered('second', 30);
    mocks.labels = [first, second].map((channelIds, sortOrder) => ({
      id: `label-${sortOrder}`,
      teamId: 'team',
      name: `Label ${sortOrder}`,
      channelIds,
      channelCount: channelIds.length,
      sortOrder,
      createdAt: '2026-01-01',
      updatedAt: '2026-01-01',
    }));
    mount();
    // Neither label's members have rows yet: the rows are the two headings.
    mocks.rail!.reportSectionRange('team_channels', { start: 1, end: 2 });
    expect(windowIds()).toEqual(second);
    mocks.rail!.reportSectionRange('team_channels', { start: 0, end: 1 });
    expect(windowIds()).toEqual(first);
  });

  it('looks up no original-rail label members while Team channels is collapsed', () => {
    mocks.sectionsEnabled = false;
    mocks.flags = ['enable-channel-tags'];
    const members = numbered('member', 40);
    mocks.labels = [
      {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: members,
        channelCount: members.length,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];
    mocks.closedGroups = ['favorites', 'team_channels'];
    mount();
    mocks.rail!.reportSectionRange('team_channels', { start: 0, end: 1 });
    expect(windowIds()).toEqual([]);
  });
});

describe('unread pages', () => {
  const section = (channelIds: string[]): ChannelLabel => ({
    id: 'section',
    teamId: 'team',
    name: 'Section',
    channelIds,
    channelCount: channelIds.length,
    sortOrder: 0,
    createdAt: '2026-01-01',
    updatedAt: '2026-01-01',
  });

  afterEach(() => {
    mocks.tab = 'browse';
  });

  it('reads every unread page while a custom section lists its unread collapsed', () => {
    mocks.flags = ['enable-channel-tags'];
    mocks.labels = [section(['member-0'])];
    mocks.collapsedLabels = ['section'];
    mount();
    expect(mocks.unreadListsEvery!()).toBe(true);
  });

  it('reads later unread pages only while a section listing them is on screen', () => {
    mocks.flags = ['enable-channel-tags'];
    mocks.labels = [section(['member-0'])];
    mocks.collapsedLabels = ['section'];
    mount();
    expect(mocks.unreadReadsMore!()).toBe(false);
    mocks.rail!.reportSectionOnScreen('label:section', true);
    expect(mocks.unreadReadsMore!()).toBe(true);
    mocks.rail!.reportSectionOnScreen('label:section', false);
    expect(mocks.unreadReadsMore!()).toBe(false);
    expect(mocks.unreadListsEvery!()).toBe(true);
  });

  it('reads later unread pages for a collapsed built-in section only on screen', () => {
    mocks.closedGroups = ['channels'];
    mount();
    expect(mocks.unreadListsEvery!()).toBe(true);
    mocks.rail!.reportSectionOnScreen('direct_messages', true);
    expect(mocks.unreadReadsMore!()).toBe(false);
    mocks.rail!.reportSectionOnScreen('channels', true);
    expect(mocks.unreadReadsMore!()).toBe(true);
  });

  it('reads the first unread page for collapsed sections that hide their unread', () => {
    mocks.flags = ['enable-channel-tags'];
    mocks.labels = [section(['member-0'])];
    mocks.collapsedLabels = ['section'];
    mocks.sectionPreferences = {
      'label:section': { unreadWhenCollapsed: false },
    };
    mount();
    expect(mocks.unreadListsEvery!()).toBe(false);
  });

  it('reads the first unread page while another tab shows', () => {
    mocks.closedGroups = ['channels'];
    mocks.tab = 'threads';
    mount();
    expect(mocks.unreadListsEvery!()).toBe(false);
  });

  it('reads the first unread page while search results show', () => {
    mocks.closedGroups = ['channels'];
    const [searchOpen, setSearchOpen] = createSignal(false);
    render(() => (
      <ChannelsRail
        localChannels={() => mocks.pool}
        sources={sources}
        searchQuery=""
        onSearchQueryChange={() => {}}
        searchOpen={searchOpen()}
        onSearchOpenChange={() => {}}
      />
    ));
    expect(mocks.unreadListsEvery!()).toBe(true);
    setSearchOpen(true);
    expect(mocks.unreadListsEvery!()).toBe(false);
  });
});

it.each([false, true])(
  'tracks unread activity for favorites outside loaded channel pages with sections enabled: %s',
  (enabled) => {
    mocks.sectionsEnabled = enabled;
    mocks.favorites = [
      {
        entityId: 'outside-page',
        entityType: 'channel',
        createdAt: '2026-01-01',
        sortOrder: 0,
      },
    ];
    mocks.referencedChannels = [{ ...channel, id: 'outside-page' }];

    mount();

    expect(mocks.additionalActivityChannels().map(({ id }) => id)).toContain(
      'outside-page'
    );
    expect(
      mocks.activityChannels().some(({ id }) => id === 'outside-page')
    ).toBe(enabled);
  }
);

it.each([false, true])(
  'shows off-page unread channels in collapsed sections only with the flag enabled: %s',
  (enabled) => {
    mocks.sectionsEnabled = enabled;
    mocks.closedGroups = ['team_channels'];
    mocks.unreadRows = [
      { ...channel, id: 'outside-page', channelType: 'team' },
    ];
    mount();
    const conversations = mocks
      .actualRows()
      .filter((row) => row.kind === 'conversation');
    expect(conversations.some((row) => row.channel.id === 'outside-page')).toBe(
      enabled
    );
  }
);

it.each(['team_channels', 'channels', 'direct_messages'] as const)(
  'adds off-page unread rows only to the collapsed %s group',
  (collapsedGroup) => {
    mocks.closedGroups = [collapsedGroup];
    mocks.unreadRows = [
      { ...channel, id: 'outside-team_channels', channelType: 'team' },
      { ...channel, id: 'outside-channels', channelType: 'private' },
      {
        ...channel,
        id: 'outside-direct_messages',
        channelType: 'direct_message',
      },
    ];

    mount();

    const offPageIds = mocks
      .actualRows()
      .flatMap((row) =>
        row.kind === 'conversation' && row.channel.id.startsWith('outside-')
          ? [row.channel.id]
          : []
      );
    expect(offPageIds).toEqual([`outside-${collapsedGroup}`]);
  }
);

it('keeps a channel whose only unread is a thread mention in a collapsed section', () => {
  mocks.closedGroups = ['team_channels'];
  mocks.unreadRows = [
    {
      ...channel,
      id: 'outside-mentioned',
      channelType: 'team',
      unreadNotifications: [],
      unreadMentions: [{ id: 'mention', state: 'unseen' }],
    },
    {
      ...channel,
      id: 'outside-replied',
      channelType: 'team',
      unreadNotifications: [],
      unreadMentions: [],
    },
  ];

  mount();

  const offPageIds = mocks
    .actualRows()
    .flatMap((row) =>
      row.kind === 'conversation' && row.channel.id.startsWith('outside-')
        ? [row.channel.id]
        : []
    );
  expect(offPageIds).toEqual(['outside-mentioned']);
});

it('omits unread rows when the collapsed group disables them', () => {
  mocks.closedGroups = ['team_channels', 'channels'];
  mocks.sectionPreferences = {
    channels: { unreadWhenCollapsed: false },
  };
  mocks.unreadRows = [
    { ...channel, id: 'outside-team', channelType: 'team' },
    { ...channel, id: 'outside-private', channelType: 'private' },
  ];

  mount();

  const offPageIds = mocks
    .actualRows()
    .flatMap((row) =>
      row.kind === 'conversation' && row.channel.id.startsWith('outside-')
        ? [row.channel.id]
        : []
    );
  expect(offPageIds).toEqual(['outside-team']);
});

it('delegates keyboard scrolling to the sectioned renderer instead of global indexes', () => {
  mount();
  mocks.scroll(0);
  expect(mocks.scrollBrowse).toHaveBeenCalledExactlyOnceWith(0, undefined);
});

it.each(['team_channels', 'channels'] as const)(
  'keeps a pressed %s row attached through a live data refresh and activates once',
  async (scope) => {
    mocks.realRenderer = true;
    vi.spyOn(HTMLElement.prototype, 'offsetParent', 'get').mockImplementation(
      function (this: HTMLElement) {
        return this.parentElement;
      }
    );
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
      function (this: HTMLElement) {
        return this.hasAttribute('data-index') ? 34 : 200;
      }
    );
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(300);
    const observers: Array<{
      callback: ResizeObserverCallback;
      targets: Element[];
    }> = [];
    vi.stubGlobal(
      'ResizeObserver',
      class {
        targets: Element[] = [];
        constructor(readonly callback: ResizeObserverCallback) {
          observers.push(this);
        }
        observe(target: Element) {
          this.targets.push(target);
        }
        unobserve(target: Element) {
          this.targets = this.targets.filter((item) => item !== target);
        }
        disconnect() {
          this.targets = [];
        }
      }
    );
    mocks.selected = undefined;
    const [channels, setChannels] = createSignal([channel]);
    const liveSources: ChannelsSources = {
      ...sources,
      team_channels: { ...source, items: () => [] },
      channels: { ...source, items: () => [] },
      [scope]: { ...source, items: channels },
      direct_messages: { ...source, items: () => [] },
    };
    const { container } = render(() => (
      <ChannelsRail
        localChannels={() => mocks.pool}
        sources={liveSources}
        searchQuery=""
        onSearchQueryChange={() => {}}
        searchOpen={false}
        onSearchOpenChange={() => {}}
      />
    ));
    for (let pass = 0; pass < 3; pass++) {
      await Promise.resolve();
      for (const observer of observers) {
        if (observer.targets.length === 0) continue;
        observer.callback(
          observer.targets.map((target) => ({
            target,
            contentRect: new DOMRect(
              0,
              0,
              300,
              target.hasAttribute('data-index') ? 34 : 200
            ),
            borderBoxSize: [
              {
                inlineSize: 300,
                blockSize: target.hasAttribute('data-index') ? 34 : 200,
              },
            ],
            contentBoxSize: [],
            devicePixelContentBoxSize: [],
          })),
          observer as unknown as ResizeObserver
        );
      }
    }
    const row = screen.getByRole('button', { name: 'One' });
    fireEvent.pointerDown(row, { pointerType: 'mouse', button: 0 });
    setChannels([{ ...channel, name: 'One updated' }]);

    expect(screen.getByRole('button', { name: 'One updated' })).toBe(row);
    expect(container.contains(row)).toBe(true);
    fireEvent.pointerUp(row, { pointerType: 'mouse', button: 0 });
    fireEvent.click(row);
    expect(mocks.select).toHaveBeenCalledExactlyOnceWith(
      { type: 'channel', id: 'one', target: undefined },
      { focusComposer: false }
    );
  }
);

it('opens search over mounted section rows', async () => {
  mocks.realRenderer = true;
  vi.spyOn(HTMLElement.prototype, 'offsetParent', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.parentElement;
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.hasAttribute('data-index') ? 34 : 200;
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(300);
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  const [searchOpen, setSearchOpen] = createSignal(false);
  render(() => (
    <ChannelsRail
      localChannels={() => mocks.pool}
      sources={{
        ...sources,
        team_channels: { ...source, items: () => [] },
        direct_messages: { ...source, items: () => [] },
        search: {
          ...source,
          items: () => [{ ...channel, id: 'found', name: 'Found' }],
        },
      }}
      searchQuery=""
      onSearchQueryChange={() => {}}
      searchOpen={searchOpen()}
      onSearchOpenChange={setSearchOpen}
    />
  ));
  await Promise.resolve();
  expect(screen.getByRole('button', { name: 'One' })).toBeTruthy();

  // Disposing the section rows must not rerun the sections being disposed.
  expect(() => setSearchOpen(true)).not.toThrow();
  await Promise.resolve();

  expect(screen.getByRole('button', { name: 'Found' })).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'One' })).toBeNull();
});

it('keeps its rows when a source re-emits equal records, and replaces only a changed one', () => {
  const other: ChannelEntity = { ...channel, id: 'two', name: 'Two' };
  // Every cache write re-emits the list with new copies of its records.
  const [items, setItems] = createSignal<ChannelEntity[]>([channel, other]);
  render(() => (
    <ChannelsRail
      localChannels={() => mocks.pool}
      sources={{
        ...sources,
        channels: { ...source, items },
        direct_messages: { ...source, items: () => [] },
        recents: { ...source, items: () => [] },
        search: { ...source, items: () => [] },
        threads: { ...source, items: () => [] },
      }}
      searchQuery=""
      onSearchQueryChange={() => {}}
      searchOpen={false}
      onSearchOpenChange={() => {}}
    />
  ));
  const rows = mocks.actualRows();
  const rowFor = (list: readonly ChannelRailRow[], id: string) =>
    list.find((row) => row.kind === 'conversation' && row.channel.id === id);
  expect(rowFor(rows, 'one')).toBeDefined();

  setItems([structuredClone(channel), structuredClone(other)]);
  expect(mocks.actualRows()).toBe(rows);

  setItems([{ ...channel, name: 'One renamed' }, structuredClone(other)]);
  const next = mocks.actualRows();
  expect(next).not.toBe(rows);
  expect(rowFor(next, 'two')).toBe(rowFor(rows, 'two'));
  expect(rowFor(next, 'one')).not.toBe(rowFor(rows, 'one'));
});

it('keeps a legacy rail row mounted and focused when its channel object changes', async () => {
  mocks.realRenderer = true;
  mocks.sectionsEnabled = false;
  vi.spyOn(HTMLElement.prototype, 'offsetParent', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.parentElement;
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.hasAttribute('data-index') ? 34 : 200;
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(300);
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(
        private readonly report: (entries: ResizeObserverEntry[]) => void
      ) {}
      // The virtualizer sizes its viewport and rows from these reports.
      observe(target: HTMLElement) {
        const height = target.hasAttribute('data-index') ? 34 : 200;
        this.report([
          {
            target,
            contentRect: { width: 300, height },
            borderBoxSize: [{ inlineSize: 300, blockSize: height }],
            contentBoxSize: [{ inlineSize: 300, blockSize: height }],
          } as unknown as ResizeObserverEntry,
        ]);
      }
      unobserve() {}
      disconnect() {}
    }
  );
  // Live rows are immutable: an unread update arrives as a new object.
  const [row, setRow] = createSignal<ChannelEntity>(channel);
  const live = { ...source, items: () => [row()] };
  render(() => (
    <ChannelsRail
      localChannels={() => mocks.pool}
      sources={{
        ...sources,
        channels: live,
        direct_messages: { ...source, items: () => [] },
      }}
      searchQuery=""
      onSearchQueryChange={() => {}}
      searchOpen={false}
      onSearchOpenChange={() => {}}
    />
  ));
  await Promise.resolve();
  const option = screen.getByRole('button', { name: 'One' });
  option.focus();
  const mounts = mocks.optionMounts;

  setRow({
    ...channel,
    name: 'One renamed',
    unreadNotifications: [
      ...(channel.unreadNotifications ?? []),
      { id: 'second', state: 'unseen', createdAt: '2026-01-02' },
    ],
  });
  await Promise.resolve();

  expect(mocks.optionMounts).toBe(mounts);
  expect(screen.getByRole('button', { name: 'One renamed' })).toBe(option);
  expect(document.activeElement).toBe(option);
});

it('offers Load more in a section whose lookups found nothing, and looks up the next members on a click', async () => {
  mocks.realRenderer = true;
  vi.spyOn(HTMLElement.prototype, 'offsetParent', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.parentElement;
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.hasAttribute('data-index') ? 34 : 200;
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(300);
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  // Every section is on screen.
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(
    DOMRect.fromRect({ x: 0, y: 0, width: 300, height: 600 })
  );
  const frame = () =>
    new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
  const ids = Array.from({ length: 200 }, (_, index) => `gone-${index}`);
  mocks.flags = ['enable-channel-tags'];
  mocks.closedGroups = ['team_channels', 'channels', 'direct_messages'];
  mocks.labels = [
    {
      id: 'section',
      teamId: 'team',
      name: 'Section',
      channelIds: ids,
      channelCount: ids.length,
      sortOrder: 0,
      createdAt: '2026-01-01',
      updatedAt: '2026-01-01',
    },
  ];
  mount();
  await frame();
  const discovered = () =>
    mocks
      .referenceWindow?.()
      .chunks.filter((chunk) => chunk.key.startsWith('unknown:'))
      .flatMap((chunk) => chunk.ids) ?? [];
  const missed: string[] = [];
  for (let step = 0; step < 10 && discovered().length > 0; step += 1) {
    missed.push(...discovered());
    mocks.setUnavailableReferenceIds([...missed]);
    await frame();
  }
  expect(missed).toEqual(ids.slice(0, 100));

  fireEvent.click(await screen.findByRole('button', { name: 'Load more' }));
  await frame();
  expect(discovered()).toEqual(ids.slice(100, 125));
  expect(screen.queryByRole('button', { name: 'Load more' })).toBeNull();
});

describe('section heading navigation', () => {
  it.each([
    ['label:first', ']', 'label:second'],
    ['label:second', '[', 'label:first'],
    ['section:team_channels', ']', 'label:first'],
    ['channel:one:label:first', ']', 'label:second'],
  ])('jumps from %s with %s to %s', (from, hotkey, to) => {
    const first: ChannelLabel = {
      id: 'first',
      name: 'First',
      channelIds: ['one'],
      channelCount: 1,
      sortOrder: 0,
      createdAt: '2026-01-01',
      updatedAt: '2026-01-01',
    };
    mocks.listRows = [
      { kind: 'section', id: 'section:team_channels', group: 'team_channels' },
      {
        kind: 'label',
        id: 'label:first',
        group: 'team_channels',
        localIndex: 1,
        label: first,
      },
      {
        kind: 'conversation',
        id: 'channel:one:label:first',
        group: 'team_channels',
        scope: 'team_channels',
        localIndex: 2,
        channel,
        labelId: 'first',
      },
      {
        kind: 'label',
        id: 'label:second',
        group: 'team_channels',
        localIndex: 3,
        label: { ...first, id: 'second', name: 'Second' },
      },
    ];
    mocks.focusedRow = mocks.listRows.find((row) => row.id === from);
    mount();

    expect(mocks.hotkeys.get(hotkey)?.()).toBe(true);
    expect(mocks.focusSet).toHaveBeenCalledExactlyOnceWith(to, {
      reason: 'keyboard',
    });
    expect(mocks.scrollBrowse).toHaveBeenCalledExactlyOnceWith(
      mocks.listRows.findIndex((row) => row.id === to),
      undefined
    );
  });
});

describe('explicit channel activation read marking', () => {
  it('resolves an uncached favorite before opening a split with top-level read marking', async () => {
    mocks.favoriteId = 'uncached';
    let resolve!: (channel: ChannelEntity) => void;
    mocks.fetchChannel.mockReturnValueOnce(
      new Promise((done) => {
        resolve = done;
      })
    );
    mount();
    fireEvent.click(screen.getByRole('button'), { shiftKey: true });
    expect(mocks.fetchChannel).toHaveBeenCalledExactlyOnceWith('uncached');
    expect(mocks.openSplit).not.toHaveBeenCalled();
    const full = { ...hydrated, id: 'uncached' };
    resolve(full);
    await waitFor(() =>
      expect(mocks.openSplit).toHaveBeenCalledExactlyOnceWith(full, {
        openInNewSplit: true,
        referredFrom: 'channels',
        notificationSource: mocks.source,
        channelNavigation: 'latest',
        channelReadScope: 'top-level',
      })
    );
    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it('discards a pending favorite split when another uncached favorite is selected', async () => {
    mocks.favoriteId = 'uncached';
    let resolve!: (channel: ChannelEntity) => void;
    mocks.fetchChannel.mockReturnValueOnce(
      new Promise((done) => {
        resolve = done;
      })
    );
    mount();
    fireEvent.click(screen.getByRole('button'), { shiftKey: true });
    mocks.favoriteId = 'another';
    fireEvent.click(screen.getByRole('button'));
    expect(mocks.select).toHaveBeenCalledExactlyOnceWith(
      { type: 'channel', id: 'another' },
      { focusComposer: false }
    );
    resolve({ ...hydrated, id: 'uncached' });
    await Promise.resolve();
    expect(mocks.openSplit).not.toHaveBeenCalled();
    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it('does not open an unavailable uncached favorite or mark notifications read', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    try {
      mocks.favoriteId = 'uncached';
      mocks.fetchChannel.mockRejectedValueOnce(
        new Error('Conversation is unavailable')
      );
      mount();
      fireEvent.click(screen.getByRole('button'), { shiftKey: true });
      await waitFor(() => expect(mocks.failure).toHaveBeenCalledOnce());
      expect(mocks.openSplit).not.toHaveBeenCalled();
      expect(mocks.markRead).not.toHaveBeenCalled();
    } finally {
      log.mockRestore();
    }
  });

  it('selects a different channel immediately and leaves hydration to the destination', () => {
    mocks.selected = { type: 'channel', id: 'previous' };
    mount();
    fireEvent.click(screen.getByRole('button'));
    expect(mocks.select).toHaveBeenCalledExactlyOnceWith(
      { type: 'channel', id: channel.id },
      { focusComposer: false }
    );
    expect(mocks.hydrate).not.toHaveBeenCalled();
    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it('does not fetch or mark notifications when a channel switch is rejected', () => {
    mocks.selected = undefined;
    mocks.select.mockReturnValue(false);
    mount();
    fireEvent.click(screen.getByRole('button'));
    expect(mocks.hydrate).not.toHaveBeenCalled();
    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it('preserves an explicit search target when selecting before hydration', () => {
    mocks.selected = undefined;
    mocks.row = {
      ...channel,
      target: { messageId: 'reply', threadId: 'thread' },
    };
    mount();
    fireEvent.click(screen.getByRole('button'));
    expect(mocks.select).toHaveBeenCalledExactlyOnceWith(
      {
        type: 'channel',
        id: channel.id,
        target: { messageId: 'reply', threadId: 'thread' },
      },
      { focusComposer: false }
    );
    expect(mocks.hydrate).not.toHaveBeenCalled();
  });

  it('discards a pending re-click when another channel is selected', async () => {
    let resolve!: (channel: WithNotification<ChannelEntity>) => void;
    mocks.hydrate.mockReturnValueOnce(
      new Promise((done) => {
        resolve = done;
      })
    );
    mount();
    fireEvent.click(screen.getByRole('button'));
    mocks.row = { ...channel, id: 'two' };
    fireEvent.click(screen.getByRole('button'));
    expect(mocks.select).toHaveBeenCalledExactlyOnceWith(
      { type: 'channel', id: 'two' },
      { focusComposer: false }
    );
    resolve(hydrated);
    await Promise.resolve();
    expect(mocks.select).toHaveBeenCalledOnce();
    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it('marks the full channel on every accepted click, including the already-selected route', async () => {
    mocks.selected = { type: 'channel', id: channel.id };
    mount();
    fireEvent.click(screen.getByRole('button'));
    await waitFor(() =>
      expect(mocks.markRead).toHaveBeenCalledExactlyOnceWith(
        hydrated,
        mocks.source,
        { channelReadScope: 'top-level' }
      )
    );
    expect(mocks.navigate).toHaveBeenCalledOnce();
    const refreshed = { ...hydrated, notifications: () => [] };
    mocks.hydrate.mockReturnValue(refreshed);
    fireEvent.click(screen.getByRole('button'));
    await waitFor(() => expect(mocks.markRead).toHaveBeenCalledTimes(2));
    expect(mocks.markRead).toHaveBeenLastCalledWith(refreshed, mocks.source, {
      channelReadScope: 'top-level',
    });
    expect(mocks.navigate).toHaveBeenCalledTimes(2);
  });

  it('awaits native async hydration when telemetry replaces the global Promise constructor', async () => {
    const NativePromise = globalThis.Promise;
    let resolve!: (channel: WithNotification<ChannelEntity>) => void;
    const pending = (async () =>
      await new NativePromise<WithNotification<ChannelEntity>>((done) => {
        resolve = done;
      }))();
    class InstrumentedPromise<T> extends NativePromise<T> {}
    vi.stubGlobal('Promise', InstrumentedPromise);
    mocks.hydrate.mockReturnValue(pending);
    try {
      expect(pending instanceof Promise).toBe(false);
      mount();
      fireEvent.click(screen.getByRole('button'));
      expect(mocks.select).not.toHaveBeenCalled();
      expect(mocks.markRead).not.toHaveBeenCalled();
      resolve(hydrated);
      await waitFor(() =>
        expect(mocks.markRead).toHaveBeenCalledExactlyOnceWith(
          hydrated,
          mocks.source,
          { channelReadScope: 'top-level' }
        )
      );
    } finally {
      resolve(hydrated);
      await pending;
      vi.unstubAllGlobals();
    }
  });

  it('does not mark a rejected selection or a non-participant channel', () => {
    mount();
    mocks.select.mockReturnValue(false);
    fireEvent.click(screen.getByRole('button'));
    expect(mocks.markRead).not.toHaveBeenCalled();
    mocks.select.mockReturnValue(true);
    mocks.hydrate.mockReturnValue({ ...hydrated, isParticipant: false });
    fireEvent.click(screen.getByRole('button'));
    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it('ignores superseded hydration', async () => {
    let resolve!: (channel: WithNotification<ChannelEntity>) => void;
    mocks.hydrate.mockReturnValueOnce(
      new Promise((value) => {
        resolve = value;
      })
    );
    mount();
    fireEvent.click(screen.getByRole('button'));
    expect(mocks.select).not.toHaveBeenCalled();
    expect(mocks.openSplit).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button'));
    await waitFor(() => expect(mocks.select).toHaveBeenCalledOnce());
    resolve(hydrated);
    await Promise.resolve();
    expect(mocks.select).toHaveBeenCalledOnce();
    expect(mocks.openSplit).not.toHaveBeenCalled();
    expect(mocks.markRead).toHaveBeenCalledExactlyOnceWith(
      hydrated,
      mocks.source,
      { channelReadScope: 'top-level' }
    );
  });

  it('opens a shift-click at latest without waiting for notifications', () => {
    mocks.hydrate.mockReturnValue(new Promise(() => {}));
    mount();
    fireEvent.click(screen.getByRole('button'), { shiftKey: true });
    expect(mocks.openSplit).toHaveBeenCalledExactlyOnceWith(channel, {
      openInNewSplit: true,
      referredFrom: 'channels',
      notificationSource: mocks.source,
      channelNavigation: 'latest',
      channelReadScope: 'top-level',
    });
    expect(mocks.hydrate).not.toHaveBeenCalled();
    expect(mocks.select).not.toHaveBeenCalled();
  });

  it('reports hydration failures without marking a re-click read', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.hydrate.mockRejectedValueOnce(new Error('failed'));
    try {
      mount();
      fireEvent.click(screen.getByRole('button'));
      await waitFor(() => expect(mocks.failure).toHaveBeenCalledOnce());
      expect(mocks.markRead).not.toHaveBeenCalled();
      expect(mocks.select).not.toHaveBeenCalled();
      expect(mocks.openSplit).not.toHaveBeenCalled();
    } finally {
      log.mockRestore();
    }
  });
});

describe('composer focus on opening a conversation', () => {
  beforeEach(() => {
    mocks.selected = { type: 'channel', id: 'previous' };
  });

  it.each(['mouse', 'touch'])(
    'leaves the keyboard in the rail after a %s click',
    (modality) => {
      document.documentElement.dataset.modality = modality;
      mount();
      fireEvent.click(screen.getByRole('button'));
      expect(mocks.select).toHaveBeenCalledExactlyOnceWith(
        { type: 'channel', id: channel.id },
        { focusComposer: false }
      );
    }
  );

  it('asks a conversation opened with Enter for its composer focus', () => {
    document.documentElement.dataset.modality = 'keyboard';
    mount();
    mocks.activate(undefined, 'keyboard');
    expect(mocks.select).toHaveBeenCalledExactlyOnceWith(
      { type: 'channel', id: channel.id },
      { focusComposer: true }
    );
  });

  it('asks the open conversation for its composer focus again on Enter', () => {
    mocks.selected = { type: 'channel', id: channel.id };
    document.documentElement.dataset.modality = 'keyboard';
    mount();
    mocks.activate(undefined, 'keyboard');
    expect(mocks.select).toHaveBeenCalledExactlyOnceWith(
      { type: 'channel', id: channel.id },
      { focusComposer: true }
    );
  });

  it('previews a conversation reached by arrowing without asking for focus or another split', () => {
    vi.useFakeTimers();
    document.documentElement.dataset.modality = 'keyboard';
    mount();
    mocks.onNavigate({
      result: {
        item: {
          kind: 'conversation',
          id: 'channel:one',
          scope: 'channels',
          localIndex: 0,
          channel,
        },
      },
    });
    vi.advanceTimersByTime(150);
    // Another split already showing it keeps the rail's split, and its keys.
    expect(mocks.select).toHaveBeenCalledExactlyOnceWith(channel, {
      keepActive: true,
    });
  });

  it('keeps a rail that fills a narrow split on screen while arrowing', () => {
    vi.useFakeTimers();
    document.documentElement.dataset.modality = 'keyboard';
    mocks.shell.fillsShell = true;
    mount();
    mocks.onNavigate({
      result: {
        item: {
          kind: 'conversation',
          id: 'channel:one',
          scope: 'channels',
          localIndex: 0,
          channel,
        },
      },
    });
    vi.advanceTimersByTime(150);
    expect(mocks.select).not.toHaveBeenCalled();
  });
});

describe('Esc back to the sidebar', () => {
  it('focuses the open conversation on its row', () => {
    mount();
    expect(mocks.focusRailRow(channel.id)).toBe(true);
    expect(document.activeElement).toBe(screen.getByTestId('rail'));
    expect(mocks.focusSet).toHaveBeenCalledWith('channel:one', {
      reason: 'keyboard',
    });
    expect(mocks.shell.expand).not.toHaveBeenCalled();
  });

  it('opens a collapsed sidebar for the row', () => {
    mocks.shell.collapsed = true;
    mount();
    expect(mocks.focusRailRow(channel.id)).toBe(true);
    expect(mocks.shell.expand).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(screen.getByTestId('rail'));
  });

  it('leaves Esc to a narrow split that shows the conversation alone', () => {
    mocks.shell.collapsed = true;
    mocks.shell.canCollapse = false;
    mount();
    expect(mocks.focusRailRow(channel.id)).toBe(false);
    expect(mocks.shell.expand).not.toHaveBeenCalled();
  });
});

describe('channel row presses', () => {
  // jsdom has no PointerEvent, so a press is a MouseEvent tagged as one.
  const press = (init: { pointerType: string; button: number }) => {
    const event = new MouseEvent('pointerdown', {
      bubbles: true,
      button: init.button,
    });
    Object.defineProperty(event, 'pointerType', { value: init.pointerType });
    screen.getByRole('button').dispatchEvent(event);
  };

  it('starts the latest messages on a primary mouse press', () => {
    mount();
    press({ pointerType: 'mouse', button: 0 });
    expect(mocks.prefetch).toHaveBeenCalledExactlyOnceWith('one');
  });

  it('leaves touch presses, other buttons, and the Threads tab alone', () => {
    mount();
    press({ pointerType: 'touch', button: 0 });
    press({ pointerType: 'mouse', button: 2 });
    cleanup();
    mocks.tab = 'threads';
    mount();
    press({ pointerType: 'mouse', button: 0 });
    expect(mocks.prefetch).not.toHaveBeenCalled();
  });

  it('leaves a row that opens at a message to the target prefetch', () => {
    mocks.row = { ...channel, target: { messageId: 'message' } };
    mount();
    press({ pointerType: 'mouse', button: 0 });
    expect(mocks.prefetch).not.toHaveBeenCalled();
  });
});

describe('section creation', () => {
  it('uses the dialog and reveals the saved section only after it closes', async () => {
    let close!: () => void;
    const closed = new Promise<void>((resolve) => {
      close = resolve;
    });
    const onSectionCreated = vi.fn();
    mocks.createSection.mockResolvedValueOnce({ id: 'created-section' });
    mocks.promptSection.mockImplementationOnce(async (props) => {
      await props.onConfirm({ name: 'New section', scope: 'personal' });
      await closed;
    });
    let actions!: ReturnType<typeof useChannelLabelActions>;
    render(() => {
      const owner = getOwner();
      actions = useChannelLabelActions({
        sectionsEnabled: () => true,
        channelTagsEnabled: () => true,
        labelsAvailable: () => true,
        labelsUnavailableReason: () => '',
        sharedLabels: () => false,
        labels: () => [],
        channelsById: () => new Map(),
        searchResults: () => [],
        labelDialogOwner: () => owner,
        setGroupOpen: vi.fn(),
        setLabelOpen: vi.fn(),
        onSectionCreated,
      });
      return null;
    });
    const pending = actions.createLabel([]);
    await waitFor(() => expect(mocks.createSection).toHaveBeenCalledOnce());
    expect(onSectionCreated).not.toHaveBeenCalled();
    close();
    await pending;
    expect(onSectionCreated).toHaveBeenCalledExactlyOnceWith('created-section');
  });
});

describe('section editing', () => {
  it.each([false, true])(
    'confirms a team transfer once and honors cancellation (%s)',
    async (confirmed) => {
      const label: ChannelLabel = {
        id: 'section',
        teamId: 'team',
        name: 'Section',
        channelIds: [],
        channelCount: 0,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      };
      const rule = { attribute: 'name' as const, contains: 'support' };
      mocks.confirmDialog.mockResolvedValueOnce(confirmed);
      mocks.updateSection.mockResolvedValueOnce(undefined);
      mocks.promptSection.mockImplementationOnce(async (props) => {
        expect(props.initial).toBe(label);
        expect(
          await props.onConfirm({ name: 'Support', rule, scope: 'personal' })
        ).toBe(confirmed);
      });
      let actions!: ReturnType<typeof useChannelLabelActions>;
      render(() => {
        const owner = getOwner();
        actions = useChannelLabelActions({
          sectionsEnabled: () => true,
          channelTagsEnabled: () => true,
          labelsAvailable: () => true,
          labelsUnavailableReason: () => '',
          sharedLabels: () => true,
          teamId: () => 'team',
          labels: () => [label],
          channelsById: () => new Map(),
          searchResults: () => [],
          labelDialogOwner: () => owner,
          setGroupOpen: vi.fn(),
          setLabelOpen: vi.fn(),
        });
        return null;
      });
      await actions.renameLabel(label);
      expect(mocks.confirmDialog).toHaveBeenCalledOnce();
      if (confirmed) {
        expect(mocks.updateSection).toHaveBeenCalledExactlyOnceWith({
          labelId: 'section',
          name: 'Support',
          rule,
          targetScope: 'personal',
          actorId: 'viewer',
          sectionMode: true,
        });
      } else {
        expect(mocks.updateSection).not.toHaveBeenCalled();
      }
    }
  );
});

describe('section notification actions', () => {
  const label: ChannelLabel = {
    id: 'section',
    name: 'Section',
    channelIds: ['one', 'unloaded', 'one'],
    channelCount: 2,
    sortOrder: 0,
    createdAt: '2026-01-01',
    updatedAt: '2026-01-01',
  };

  const mountActions = (
    labels: () => ChannelLabel[] = () => [label],
    enabled: () => boolean = () => true,
    favorites: () => Favorite[] = () => []
  ) => {
    let actions!: ReturnType<typeof useChannelSectionNotifications>;

    render(() => {
      const owner = getOwner();
      actions = useChannelSectionNotifications({
        enabled,
        labelsAvailable: enabled,
        labels,
        favorites,
        dialogOwner: () => owner,
      });
      return null;
    });

    return actions;
  };

  it('marks the complete section membership read', async () => {
    const actions = mountActions();
    await actions.markSectionRead('label:section');
    expect(mocks.markChannelsAsRead).toHaveBeenCalledExactlyOnceWith([
      'one',
      'unloaded',
    ]);
    expect(mocks.bulkPreferences).not.toHaveBeenCalled();
  });

  it('discards a mark-read action when the account changes during membership lookup', async () => {
    let finish!: (channels: { id: string }[]) => void;
    mocks.readComplete.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        })
    );
    const actions = mountActions();
    const pending = actions.markSectionRead('team_channels');
    mocks.userId = 'another-viewer';
    finish([{ id: 'one' }]);
    await pending;
    expect(mocks.markChannelsAsRead).not.toHaveBeenCalled();
  });

  it('discards a mark-read action when the same viewer signs in again during membership lookup', async () => {
    let finish!: (channels: { id: string }[]) => void;
    mocks.readComplete.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        })
    );
    const actions = mountActions();
    const pending = actions.markSectionRead('team_channels');
    signInAgain();
    finish([{ id: 'one' }]);
    await pending;
    expect(mocks.markChannelsAsRead).not.toHaveBeenCalled();
  });
  it('submits all section members through one bulk operation', async () => {
    const current = {
      ...label,
      channelIds: Array.from({ length: 16 }, (_, index) => `channel-${index}`),
    };
    const actions = mountActions(() => [current]);
    await actions.muteSection('label:section', true);

    expect(mocks.bulkPreferences).toHaveBeenCalledExactlyOnceWith({
      actorId: 'viewer',
      items: current.channelIds.map((item_id) => ({
        item_type: 'channel',
        item_id,
      })),
      muted: true,
    });
    expect(actions.sectionNotificationsDisabled('label:section')).toBe(false);
  });

  it('uses the complete current membership instead of loaded rows or a stale snapshot', async () => {
    let current = label;
    const actions = mountActions(() => [current]);

    await actions.muteSection('label:section', true);

    expect(mocks.source.muteEntity.mock.calls).toEqual([
      [{ type: 'channel', id: 'one' }],
      [{ type: 'channel', id: 'unloaded' }],
    ]);

    current = { ...label, channelIds: ['new-member'] };
    await actions.snoozeSection('label:section');

    expect(mocks.snooze).toHaveBeenCalledWith(
      [{ item_type: 'channel', item_id: 'new-member' }],
      { owner: expect.anything() }
    );
  });

  it('keeps successful writes when one member fails and blocks duplicate actions until settled', async () => {
    let finish!: () => void;
    mocks.source.muteEntity
      .mockRejectedValueOnce(new Error('offline'))
      .mockImplementationOnce(
        () =>
          new Promise<void>((resolve) => {
            finish = resolve;
          })
      );
    const actions = mountActions();

    const pending = actions.muteSection('label:section', true);
    expect(actions.sectionNotificationsDisabled('label:section')).toBe(true);

    await actions.muteSection('label:section', false);
    await actions.snoozeSection('label:section');

    expect(mocks.source.muteEntity).toHaveBeenCalledTimes(2);
    expect(mocks.source.unmuteEntity).not.toHaveBeenCalled();
    expect(mocks.snooze).not.toHaveBeenCalled();

    finish();
    await pending;

    expect(actions.sectionNotificationsDisabled('label:section')).toBe(false);
    expect(mocks.failure).toHaveBeenCalledExactlyOnceWith(
      'Muted 1 of 2 items; 1 failed'
    );
    expect(mocks.success).not.toHaveBeenCalled();
  });

  it('unmutes all current members without changing section membership', async () => {
    const actions = mountActions();
    await actions.muteSection('label:section', false);

    expect(mocks.source.unmuteEntity.mock.calls).toEqual([
      [{ type: 'channel', id: 'one' }],
      [{ type: 'channel', id: 'unloaded' }],
    ]);
    expect(label.channelIds).toEqual(['one', 'unloaded', 'one']);
  });

  it('refuses disabled or deleted sections', async () => {
    let enabled = false;
    let current = [label];
    const actions = mountActions(
      () => current,
      () => enabled
    );

    await actions.muteSection('label:section', true);
    await actions.snoozeSection('label:section');

    enabled = true;
    current = [];

    await actions.muteSection('label:section', true);
    await actions.snoozeSection('label:section');

    expect(mocks.source.muteEntity).not.toHaveBeenCalled();
    expect(mocks.snooze).not.toHaveBeenCalled();
  });

  it('does not block a new account or clear its pending action when an older batch finishes', async () => {
    let finishFirst!: () => void;
    let finishSecond!: () => void;
    mocks.source.muteEntity
      .mockImplementationOnce(
        () =>
          new Promise<void>((resolve) => {
            finishFirst = resolve;
          })
      )
      .mockImplementationOnce(
        () =>
          new Promise<void>((resolve) => {
            finishSecond = resolve;
          })
      );

    let current = { ...label, channelIds: ['one'] };
    const actions = mountActions(() => [current]);
    const first = actions.muteSection('label:section', true);

    mocks.userId = 'another-viewer';
    current = { ...label, channelIds: ['two'] };

    expect(actions.sectionNotificationsDisabled('label:section')).toBe(false);
    const second = actions.muteSection('label:section', true);
    expect(mocks.source.muteEntity.mock.calls).toEqual([
      [{ type: 'channel', id: 'one' }],
      [{ type: 'channel', id: 'two' }],
    ]);

    finishFirst();
    await first;

    expect(mocks.success).not.toHaveBeenCalled();
    expect(mocks.failure).not.toHaveBeenCalled();
    expect(actions.sectionNotificationsDisabled('label:section')).toBe(true);

    finishSecond();
    await second;

    expect(actions.sectionNotificationsDisabled('label:section')).toBe(false);
    expect(mocks.failure).not.toHaveBeenCalled();
  });

  it('targets channel favorites without loading rows or touching other favorite types', async () => {
    const favorites: Favorite[] = [
      {
        entityType: 'channel',
        entityId: 'unloaded',
        createdAt: '2026-01-01',
        sortOrder: 0,
      },
      {
        entityType: 'document',
        entityId: 'document',
        createdAt: '2026-01-01',
        sortOrder: 1,
      },
    ];
    const actions = mountActions(
      () => [],
      () => true,
      () => favorites
    );

    await actions.muteSection('favorites', true);
    await actions.snoozeSection('favorites');

    expect(mocks.source.muteEntity).toHaveBeenCalledExactlyOnceWith({
      type: 'channel',
      id: 'unloaded',
    });
    expect(mocks.snooze).toHaveBeenCalledWith(
      [{ item_type: 'channel', item_id: 'unloaded' }],
      { owner: expect.anything() }
    );
    expect(mocks.readComplete).not.toHaveBeenCalled();
  });

  it.each(['channels', 'team_channels', 'direct_messages'] as const)(
    'resolves complete %s membership before applying notification updates',
    async (section) => {
      const actions = mountActions();
      await actions.muteSection(section, false);

      expect(mocks.readComplete).toHaveBeenCalledOnce();
      expect(mocks.source.unmuteEntity.mock.calls).toEqual([
        [{ type: 'channel', id: 'one' }],
        [{ type: 'channel', id: 'unloaded' }],
      ]);
    }
  );

  it.each(['account', 'unmount'] as const)(
    'discards membership resolved after %s changes',
    async (change) => {
      let resolve!: (channels: { id: string }[]) => void;
      mocks.readComplete.mockImplementationOnce(
        () =>
          new Promise((done) => {
            resolve = done;
          })
      );
      const actions = mountActions();
      const pending = actions.snoozeSection('team_channels');
      expect(actions.sectionNotificationsDisabled('favorites')).toBe(true);

      if (change === 'account') {
        mocks.userId = 'another-viewer';
      } else {
        cleanup();
      }

      resolve([{ id: 'unloaded' }]);
      await pending;

      expect(mocks.snooze).not.toHaveBeenCalled();
      expect(mocks.source.muteEntity).not.toHaveBeenCalled();
    }
  );

  it('ends the membership read when the rail goes, without reporting a failure', async () => {
    let read: AbortSignal | undefined;
    mocks.readComplete.mockImplementationOnce(
      (signal) =>
        new Promise((_, reject) => {
          read = signal;
          signal?.addEventListener('abort', () => reject(signal.reason));
        })
    );
    const actions = mountActions();
    const pending = actions.muteSection('team_channels', true);
    expect(read?.aborted).toBe(false);

    cleanup();

    expect(read?.aborted).toBe(true);
    await expect(pending).resolves.toBeUndefined();
    expect(mocks.failure).not.toHaveBeenCalled();
    expect(mocks.source.muteEntity).not.toHaveBeenCalled();
  });

  it('ends the membership read when the viewer signs in again, though the rail stays', async () => {
    let read: AbortSignal | undefined;
    mocks.readComplete.mockImplementationOnce(
      (signal) =>
        new Promise((_, reject) => {
          read = signal;
          signal?.addEventListener('abort', () => reject(signal.reason));
        })
    );
    const actions = mountActions();
    const pending = actions.muteSection('team_channels', true);
    expect(read?.aborted).toBe(false);

    signInAgain();

    await waitFor(() => expect(read?.aborted).toBe(true));
    await expect(pending).resolves.toBeUndefined();
    expect(mocks.failure).not.toHaveBeenCalled();
    expect(mocks.source.muteEntity).not.toHaveBeenCalled();
  });

  it('keeps the section retryable after membership lookup fails without applying partial updates', async () => {
    const error = new Error('offline');
    mocks.readComplete.mockRejectedValueOnce(error);
    const actions = mountActions();

    await expect(actions.muteSection('team_channels', true)).rejects.toThrow(
      error
    );

    expect(actions.sectionNotificationsDisabled('team_channels')).toBe(false);
    expect(mocks.source.muteEntity).not.toHaveBeenCalled();
    expect(mocks.failure).toHaveBeenCalledOnce();

    await actions.muteSection('team_channels', true);
    expect(mocks.source.muteEntity).toHaveBeenCalledTimes(2);
  });
});

it('lists every joined DM under Team or External once the viewer has a team', () => {
  mocks.teamMemberIds = new Set(['viewer', 'macro|ada@example.com']);
  const dm = (
    id: string,
    partner: string,
    written: boolean
  ): ChannelEntity => ({
    ...channel,
    id,
    channelType: 'direct_message',
    unreadNotifications: [],
    participantIds: ['viewer', partner],
    latestRootMessage: written
      ? {
          messageId: `${id}-message`,
          senderId: partner,
          content: 'Hello',
          mentions: [],
          createdAt: '2026-12-01T12:00:00Z',
        }
      : undefined,
  });
  mocks.pool = [
    dm('teammate', 'macro|Ada@example.com', false),
    dm('client', 'macro|cy@example.org', true),
    dm('unwritten', 'macro|dee@example.org', false),
    { ...dm('left', 'macro|eve@example.org', true), isParticipant: false },
  ];

  mount();

  const directMessages = mocks
    .actualRows()
    .flatMap((row) =>
      row.kind === 'direct-message-group' ||
      (row.kind === 'conversation' && row.group === 'direct_messages')
        ? [row.id]
        : []
    );
  expect(directMessages).toEqual([
    'direct-message-group:team',
    'channel:teammate',
    'direct-message-group:external',
    'channel:client',
  ]);
});

it('keeps Direct messages one list for a viewer on no team', () => {
  mocks.pool = [
    {
      ...channel,
      id: 'client',
      channelType: 'direct_message',
      participantIds: ['viewer', 'macro|cy@example.org'],
    },
  ];

  mount();

  expect(
    mocks.actualRows().some((row) => row.kind === 'direct-message-group')
  ).toBe(false);
});
