import {
  createListController,
  type ListScrollHandle,
  listOwnedSlotName,
  useListInteractions,
} from '@app/components/list';
import {
  useViewControlHotkeys,
  useViewShell,
} from '@app/components/view-shell';
import {
  type ChannelPreviewSelection,
  channelPreviewSelection,
  getChannelEntityTarget,
  markChannelNotificationsSeenOnOpen,
  navigateChannelEntityToTarget,
  openEntityInSplitFromUnifiedList,
} from '@app/features/next-soup/utils';
import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useFlow, usePending } from '@app/observability/flow';
import { favoriteSplitContent } from '@app/util/favorites';
import { prefetchLatestChannelMessages } from '@channel/queries/prefetch-channel-target';
import {
  useGlobalBlockOrchestrator,
  useGlobalNotificationSource,
} from '@components/app/GlobalAppState';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  useSplitPanelOrThrow,
  withSplitPanelOwner,
} from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import { enableChannelTags } from '@core/constant/featureFlags';
import { useChannelDirectory } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { createHotkeyGroup, registerHotkey } from '@core/hotkey/hotkeys';
import { arrayEquals, deepEqual, setEquals } from '@core/util/compareUtils';
import { thrownResultErrorHasCode } from '@core/util/result';
import type { ChannelEntity, WithNotification } from '@entity';
import { Telemetry } from '@macro-inc/observability';
import { createChannelNotificationSettings } from '@notifications/primitives/create-channel-notification-settings';
import { hydrateChannelNotificationSelection } from '@queries/channel/notification-selection';
import { fetchChannelSelectionById } from '@queries/channel/selection-by-id';
import {
  type ChannelWindowSlice,
  channelIdWindow,
  useChannelWindow,
} from '@queries/channel/window';
import { useChannelLabelsQuery } from '@queries/channel-labels/channel-labels';
import { useFavoritesData } from '@queries/favorites/favorites';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import { debounce } from '@solid-primitives/scheduled';
import { useDragDropContext } from '@thisbeyond/solid-dnd';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  getOwner,
  on,
  onCleanup,
  Show,
  startTransition,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { useChannelsView } from '../../channels-view-context';
import {
  canAssignChannel,
  filterChannelLabelMembers,
} from '../../core/channel-label-eligibility';
import {
  advanceMemberDiscovery,
  keepDiscoveredRecords,
  type MemberDiscovery,
  type MemberDiscoverySources,
  memberDiscoveryBudget,
  memberDiscoveryStatus,
} from '../../core/member-discovery';
import { resolveChannelLabelMemberships } from '../../core/smart-tags';
import {
  DIRECT_MESSAGE_GROUPS,
  type DirectMessageGroup,
  isDirectMessageGroupKey,
} from '../../core/teammate-dms';
import {
  useDirectMessageGroups,
  withJoinedDirectMessages,
} from '../../primitives/teammate-dms';
import {
  type ChannelsSourceScope,
  type ChannelsSources,
  deduplicateChannels,
} from '../../queries';
import type {
  ChannelSectionKey,
  ChannelSectionPreferences,
  ChannelsQueryScope,
  ChannelsRailSection,
  ChannelsTab,
} from '../../types';
import {
  buildChannelRailRows as buildOriginalChannelRailRows,
  buildChannelSectionRows as buildOriginalChannelSectionRows,
} from './build-channel-rail-rows';
import {
  type ChannelLabelDragData,
  type ChannelLabelDropData,
  type ChannelLabelDropTarget,
  type ChannelRailActivationMetadata,
  type ChannelRailRow,
  type ChannelReferenceStatus,
  type ChannelSectionRange,
  type ChannelsRailContext,
  ChannelsRailProvider,
  domIdForRow,
  rowKeyForChannel,
  rowKeyForDirectMessageGroup,
  rowKeyForFavorite,
  rowKeyForLabel,
  rowKeyForSection,
} from './ChannelsRailContext';
import { ExpandedChannelsRail } from './ExpandedChannelsRail';
import {
  buildChannelRailRows,
  buildChannelSectionRows,
  getChannelRailPaginationScope,
  groupChannelRailSections,
  keepUnchangedRows,
} from './next/build-channel-rail-rows';
import { useCollapsedUnreadChannels } from './next/collapsed-unread-channels';
import { ExpandedChannelsRail as NextChannelsRail } from './next/ExpandedChannelsRail';

export { buildChannelRailRows } from './next/build-channel-rail-rows';

import { fireAndForget } from '@core/util/fireAndForget';
import { useChannelCalls } from './hooks/useChannelCalls';
import { useChannelLabelActions } from './hooks/useChannelLabelActions';
import { useChannelRailActivity } from './hooks/useChannelRailActivity';
import { useChannelSectionNotifications } from './hooks/useChannelSectionNotifications';

const LABEL_KEY_PREFIX = 'label:';
const directMessageGroupForKey = (key: string) =>
  DIRECT_MESSAGE_GROUPS.find(
    (group) => key === rowKeyForDirectMessageGroup(group)
  );
const BROWSE_QUERY_SCOPES = [
  'team_channels',
  'channels',
  'direct_messages',
] as const;
const DM_LOADING_PREVIEW_OFFSET = 80;

/** The channel a section row shows, or an empty ID for a row that shows none. */
const sectionRowChannelId = (row: ChannelRailRow) => {
  if (row.kind === 'conversation') return row.channel.id;
  if (row.kind === 'favorite' && row.favorite.entityType === 'channel') {
    return row.favorite.entityId;
  }
  return '';
};

export type ChannelsRailProps = {
  sources: ChannelsSources;
  /** Every joined channel, from the directory: stands in for rows not fetched. */
  localChannels: Accessor<ChannelEntity[]>;
  searchOpen: boolean;
  searchQuery: string;
  onSearchQueryChange: (query: string) => void;
  onSearchOpenChange: (open: boolean) => void;
  /**
   * Whether the rail lists a conversation the unread projection brings in;
   * `sources` already leave out the ones it doesn't.
   */
  listedInChat?: (channel: ChannelEntity) => boolean;
};

export function ChannelsRail(props: ChannelsRailProps) {
  const channelTagsFlag = useFeatureFlag(enableChannelTags);
  const channelTagsEnabled = createMemo(() => channelTagsFlag().enabled);
  const {
    state,
    sectionsEnabled,
    setGroupOpen,
    setLabelOpen,
    setDirectMessageGroupOpen,
    selectedChannel,
    setSelectedChannel,
    setSortBy,
    setSectionPreferences,
    setSectionOrder,
    setTab,
    tab,
    threadsEnabled,
    threadsChannelId,
    setThreadsChannelId,
    registerRailRowFocus,
  } = useChannelsView();
  const userId = useUserId();

  const {
    grouped: directMessagesGrouped,
    groupOf: directMessageGroupOf,
    channelGroupOf: channelDirectMessageGroup,
  } = useDirectMessageGroups(sectionsEnabled);
  const isDirectMessageGroupOpen = (group: DirectMessageGroup) =>
    !state.collapsedDirectMessageGroups.includes(group);
  // A collapsed group inside the open Direct messages section lists its
  // unread conversations, as a collapsed section does.
  const directMessageGroupListsUnread = () =>
    directMessagesGrouped() &&
    state.expandedGroups.direct_messages &&
    DIRECT_MESSAGE_GROUPS.some(
      (group) =>
        !isDirectMessageGroupOpen(group) &&
        (state.sectionPreferences[`direct_messages:${group}`]
          ?.unreadWhenCollapsed ??
          state.sectionPreferences.direct_messages?.unreadWhenCollapsed) !==
          false
    );

  // Dispose label dialogs when the account or rollout switches their owning UI.
  // Memo recomputation runs these cleanups even when the owner identity is unchanged.
  const labelDialogOwner = createMemo(() => {
    userId();
    sectionsEnabled();
    channelTagsEnabled();
    return getOwner();
  });

  const panel = useSplitPanelOrThrow();
  const layout = useSplitLayout();
  const shell = useViewShell();
  const notificationSource = useGlobalNotificationSource();
  const orchestrator = useGlobalBlockOrchestrator();
  let activation = 0;
  onCleanup(() => activation++);

  const reportActivationError = (error: unknown) => {
    console.error('Failed to open conversation', error);
    toast.failure('Unable to open conversation. Please try again.');
  };

  const selectChannel = async (
    channel: WithNotification<ChannelEntity>,
    channelId: string,
    openInNewSplit: boolean,
    focusComposer = false
  ) => {
    try {
      const entity = withEntityNotifications(channel, notificationSource);
      if (openInNewSplit) {
        await openEntityInSplitFromUnifiedList(entity, {
          openInNewSplit: true,
          referredFrom: 'channels',
          notificationSource,
          channelNavigation: 'latest',
          channelReadScope: 'top-level',
        });
        return;
      }
      const selection = channelPreviewSelection(channelId, {
        target: getChannelEntityTarget(entity, {
          channelNavigation: 'latest',
        }),
      });
      const previous = selectedChannel();
      if (!setSelectedChannel(selection, { focusComposer })) return;
      // The detail owns read marking on route opens. Re-clicks refresh and
      // mark again even though the mounted route does not change.
      if (previous?.id === selection.id && channel.isParticipant !== false) {
        markChannelNotificationsSeenOnOpen(entity, notificationSource, {
          channelReadScope: 'top-level',
        });
      }
      // Repeated clicks must navigate even when the route stays the same.
      if (
        previous?.id === selection.id &&
        previous.target?.messageId === selection.target?.messageId &&
        previous.target?.threadId === selection.target?.threadId
      ) {
        await navigateChannelEntityToTarget(selection, orchestrator);
      }
    } catch (error) {
      reportActivationError(error);
    }
  };

  const selectHydratedChannel = async (
    pending: Promise<WithNotification<ChannelEntity>>,
    request: number,
    channelId: string,
    openInNewSplit: boolean,
    focusComposer = false
  ) => {
    try {
      const channel = await pending;
      if (request !== activation) return;
      // Only fetched selections need to join the browser router's transition.
      await startTransition(() => {
        if (request === activation)
          fireAndForget(
            selectChannel(channel, channelId, openInNewSplit, focusComposer),
            'channels-view'
          );
      });
    } catch (error) {
      if (request === activation) reportActivationError(error);
    }
  };

  /**
   * Enter opens a conversation to write in, so its composer takes focus. A
   * click only shows it and leaves the keyboard in the rail.
   */
  const activateChannel = (
    channel: ChannelEntity,
    openInNewSplit: boolean,
    focusComposer = false
  ) => {
    const request = ++activation;
    // Capture before hydrate/await — store proxies from the list can lose
    // fields if the query refreshes while notifications are fetched.
    const channelId = channel.id;
    if (!channelId) {
      reportActivationError(new Error('Missing channel id'));
      return;
    }
    // A split opens at the row's target or at latest, so nothing it needs
    // depends on notifications. The open hydrates them to mark the read.
    if (openInNewSplit) {
      fireAndForget(selectChannel(channel, channelId, true), 'channels-view');
      return;
    }
    // A different channel owns its loading UI and notification hydration.
    // Select it before fetching so the rail and destination respond to the
    // click immediately. Re-clicks still refresh and re-aim the open channel.
    if (selectedChannel()?.id !== channelId) {
      setSelectedChannel(
        channelPreviewSelection(channelId, {
          target: channel.target
            ? { kind: 'message', ...channel.target }
            : undefined,
        }),
        { focusComposer }
      );
      return;
    }
    const selection = hydrateChannelNotificationSelection(
      channel,
      notificationSource.withLocalOverrides
    );
    // Telemetry installs ZoneAwarePromise; native async results are not
    // instances of that constructor. Detect the pending edge structurally.
    if ('then' in selection) {
      fireAndForget(
        selectHydratedChannel(
          selection,
          request,
          channelId,
          false,
          focusComposer
        ),
        'channels-view'
      );
    } else {
      fireAndForget(
        selectChannel(selection, channelId, false, focusComposer),
        'channels-view'
      );
    }
  };

  const favoritesData = useFavoritesData({ entityType: ['channel'] });

  const listDomId = createUniqueId();

  const [sectionScrollRoots, setSectionScrollRoots] = createSignal<
    Partial<Record<ChannelsRailSection | 'threads', HTMLDivElement>>
  >({});

  const [listRoot, setListRoot] = createSignal<HTMLDivElement>();
  const [virtualizers, setVirtualizers] = createSignal<
    Partial<Record<ChannelsSourceScope, ListScrollHandle>>
  >({});
  const [browseScrollHandle, setBrowseScrollHandle] =
    createSignal<ListScrollHandle>();

  const searchQuery = () => props.searchQuery;
  const setSearchQuery = (query: string) => props.onSearchQueryChange(query);

  const [restoreListScroll, setRestoreListScroll] = createSignal(false);

  let searchInput: HTMLInputElement | undefined;

  const previewAfterNavigation = debounce(
    (channel: ChannelPreviewSelection) =>
      setSelectedChannel(channel, { keepActive: true }),
    150
  );
  onCleanup(() => previewAfterNavigation.clear());

  const closeSearch = () => {
    if (props.searchOpen) setRestoreListScroll(true);
    setSearchQuery('');
    props.onSearchOpenChange(false);
  };

  const openSearch = () => {
    props.onSearchOpenChange(true);
    queueMicrotask(() => searchInput?.focus());
  };

  const selectTab = (tab: ChannelsTab) => {
    previewAfterNavigation.clear();
    setRestoreListScroll(true);
    setTab(tab);
  };

  const channelCalls = useChannelCalls();

  const channels = createMemo(
    () =>
      deduplicateChannels([
        props.sources.team_channels.items(),
        props.sources.channels.items(),
        props.sources.direct_messages.items(),
        props.sources.recents.items(),
        props.sources.search.items(),
      ]),
    undefined,
    { equals: arrayEquals }
  );

  const searchResults = () => props.sources.search.items();
  const searchLoading = () => props.sources.search.isFetching();
  const searchError = () => props.sources.search.error();
  const retrySearch = () => props.sources.search.refresh();

  const labelsQuery = useChannelLabelsQuery();
  const personalLabelsQuery = useChannelLabelsQuery(
    'personal',
    sectionsEnabled
  );
  const sharedLabels = () =>
    !labelsQuery.isPending && Boolean(labelsQuery.data?.teamId);
  const labels = createMemo<readonly ChannelLabel[]>(
    () => {
      if (!channelTagsEnabled()) return [];
      if (!sectionsEnabled()) {
        return !labelsQuery.isPending
          ? resolveChannelLabelMemberships(
              labelsQuery.data?.labels ?? [],
              channels()
            )
          : [];
      }
      const shared =
        !labelsQuery.isPending && labelsQuery.data?.teamId
          ? labelsQuery.data.labels
          : [];
      const personal = !personalLabelsQuery.isPending
        ? (personalLabelsQuery.data?.labels ?? [])
        : [];
      return resolveChannelLabelMemberships(
        [...shared, ...personal],
        channels()
      );
    },
    [],
    { equals: deepEqual }
  );
  const labelsAvailable = () =>
    channelTagsEnabled() &&
    !labelsQuery.isPending &&
    Boolean(labelsQuery.data) &&
    (!sectionsEnabled() ||
      (!personalLabelsQuery.isPending && Boolean(personalLabelsQuery.data)));
  const labelsFailed = () =>
    channelTagsEnabled() &&
    !labelsAvailable() &&
    !labelsQuery.isPending &&
    (!sectionsEnabled() || !personalLabelsQuery.isPending) &&
    (labelsQuery.isError || (sectionsEnabled() && personalLabelsQuery.isError));
  const labelsUnavailableReason = () => {
    if (labelsAvailable()) return '';
    if (
      labelsQuery.isPending ||
      (sectionsEnabled() && personalLabelsQuery.isPending)
    )
      return t('channelSections.loading');
    const error =
      labelsQuery.error ??
      (sectionsEnabled() ? personalLabelsQuery.error : undefined);
    if (
      thrownResultErrorHasCode(error, 'UNAUTHORIZED') ||
      thrownResultErrorHasCode(error, 'FORBIDDEN')
    ) {
      return t('channelSections.noAccess');
    }
    return t('channelSections.unavailable');
  };

  const favorites = createMemo(() => favoritesData()?.favorites ?? []);
  const favoriteChannelIds = createMemo(
    () =>
      favorites()
        .filter((favorite) => favorite.entityType === 'channel')
        .map((favorite) => favorite.entityId),
    undefined,
    { equals: arrayEquals }
  );

  // Sections and favorites can reference a whole team's channels. Joined ones
  // come from the directory pool and unread ones from the unread projection;
  // only the rows on screen that no loaded list holds are fetched by ID, in
  // one bounded window, so collapsed and scrolled-away sections fetch nothing.
  const hasReferences = () =>
    favoriteChannelIds().length > 0 ||
    labels().some((label) => label.channelIds.length > 0);
  const directory = useChannelDirectory();
  // Until the directory settles, its pool may still bring a section's members.
  const directorySettled = () => directory.complete() || directory.failed();
  const poolById = createMemo(
    () => new Map(props.localChannels().map((channel) => [channel.id, channel]))
  );
  // Sections with any part on screen, open or collapsed; the section stack
  // mounts only those near the screen.
  const [sectionsOnScreen, setSectionsOnScreen] = createStore<
    Partial<Record<ChannelSectionKey, boolean>>
  >({});
  const reportSectionOnScreen = (
    section: ChannelSectionKey,
    onScreen: boolean
  ) => {
    if ((sectionsOnScreen[section] ?? false) === onScreen) return;
    setSectionsOnScreen(section, onScreen);
  };
  const isSectionOnScreen = (section: ChannelSectionKey) =>
    sectionsOnScreen[section] === true;
  const collapsedBuiltInSections = () =>
    (['team_channels', 'channels', 'direct_messages'] as const).filter(
      (section) =>
        (!state.expandedGroups[section] &&
          state.sectionPreferences[section]?.unreadWhenCollapsed !== false) ||
        (section === 'direct_messages' && directMessageGroupListsUnread())
    );
  const builtInSectionCollapsed = () =>
    sectionsEnabled() && collapsedBuiltInSections().length > 0;
  // A favorites or custom section lists every unread member while it is
  // collapsed (unless it hides them) or filtered to Unread only, and the pool
  // carries no unread state.
  const listsEveryUnreadMember = (key: ChannelSectionKey, open: boolean) => {
    const preferences = state.sectionPreferences[key];
    return open
      ? preferences?.unreadOnly === true
      : preferences?.unreadWhenCollapsed !== false;
  };
  // Every section that lists each unread member: a collapsed built-in
  // section showing its unread rows, and a favorites or custom section
  // collapsed or filtered to Unread only.
  const sectionsListingEveryUnread = createMemo((): ChannelSectionKey[] => {
    if (!sectionsEnabled()) return [];
    const keys: ChannelSectionKey[] = [...collapsedBuiltInSections()];
    if (
      favoriteChannelIds().length > 0 &&
      listsEveryUnreadMember('favorites', state.expandedGroups.favorites)
    ) {
      keys.push('favorites');
    }
    for (const label of labels()) {
      const key: ChannelSectionKey = `label:${label.id}`;
      if (
        label.channelIds.length > 0 &&
        listsEveryUnreadMember(key, !state.collapsedLabels.includes(label.id))
      ) {
        keys.push(key);
      }
    }
    return keys;
  });
  // Search results and the other tabs show no section.
  const sectionsShown = () => !props.searchOpen && tab() === 'browse';
  // Referenced rows take unread state from here: every unread channel while
  // the sections on show list each one, otherwise the newest page, which
  // section counts read. It reads further pages only while one of those
  // sections is on screen. Rows on screen also carry it in their own records.
  const unreadChannels = useCollapsedUnreadChannels(
    () => builtInSectionCollapsed() || hasReferences(),
    () => sectionsShown() && sectionsListingEveryUnread().length > 0,
    () => sectionsListingEveryUnread().some(isSectionOnScreen)
  );
  const collapsedUnread = () =>
    builtInSectionCollapsed() ? unreadChannels() : [];
  const loadedChannelIds = createMemo(
    () =>
      new Set(
        [...channels(), ...unreadChannels()].map((channel) => channel.id)
      ),
    undefined,
    { equals: setEquals }
  );

  const [sectionRanges, setSectionRanges] = createStore<
    Partial<Record<ChannelSectionKey, ChannelSectionRange>>
  >({});
  const reportSectionRange = (
    section: ChannelSectionKey,
    range: ChannelSectionRange | undefined
  ) => {
    const current = sectionRanges[section];
    if (current?.start === range?.start && current?.end === range?.end) return;
    setSectionRanges(section, range);
  };

  // The window reads rows built from its own records. Its slices are function
  // declarations below, so it can be built here, and they read those rows only
  // once a section has reported what it shows, after the first layout.
  const referenceIds = createMemo(() =>
    sectionsEnabled()
      ? channelIdWindow(onScreenReferenceSlices())
      : channelIdWindow(legacyReferenceSlices())
  );
  const referenceWindow = useChannelWindow(referenceIds, () => true);
  usePending('channels.sidebar.references', () => referenceWindow.isLoading());
  const flow = useFlow();
  createEffect(
    on(referenceIds, (window) => {
      flow.span.setAttr('channels.sidebar.references.ids', window.size);
      flow.span.setAttr('channels.sidebar.references.dropped', window.dropped);
    })
  );
  // Rows that scrolled away keep their last record unless the pool has a
  // live one; the pool and unread projection keep joined channels current.
  const isLabelOpen = (labelId: string) =>
    !state.collapsedLabels.includes(labelId);
  const discoversMembers = (label: ChannelLabel) =>
    sectionsEnabled() &&
    isLabelOpen(label.id) &&
    state.sectionPreferences[`label:${label.id}`]?.unreadOnly !== true;
  // What discovery found stays while its section is open, past the window's
  // retention; the pool keeps joined channels itself.
  const discoveredChannels = createMemo<ReadonlyMap<string, ChannelEntity>>(
    (previous) => {
      const pool = poolById();
      return keepDiscoveredRecords(
        previous,
        new Set(
          labels()
            .filter(discoversMembers)
            .flatMap((label) => label.channelIds)
        ),
        referenceWindow.channels().filter((channel) => !pool.has(channel.id)),
        referenceWindow.unavailableIds()
      );
    },
    new Map()
  );
  const retainedChannels = createMemo(
    () => {
      const pool = poolById();
      return referenceWindow
        .retained()
        .filter((channel) => !pool.has(channel.id));
    },
    undefined,
    { equals: arrayEquals }
  );
  // Only a label puts a fetched channel in the channel-section lists.
  const labelledChannels = createMemo<ChannelEntity[]>(
    () => {
      if (!channelTagsEnabled()) return [];
      const labelled = new Set(labels().flatMap((label) => label.channelIds));
      return deduplicateChannels([
        referenceWindow.channels(),
        unreadChannels(),
      ]).filter((channel) => labelled.has(channel.id));
    },
    [],
    { equals: arrayEquals }
  );

  const allChannels = createMemo(
    () =>
      deduplicateChannels([channels(), labelledChannels(), collapsedUnread()]),
    undefined,
    { equals: arrayEquals }
  );
  // Every channel a row can show: loaded records first, then pool stand-ins.
  const membersById = createMemo(
    () => {
      const members = new Map<string, ChannelEntity>();
      for (const channel of [
        ...allChannels(),
        ...referenceWindow.channels(),
        ...unreadChannels(),
      ]) {
        if (!members.has(channel.id)) members.set(channel.id, channel);
      }
      for (const [id, channel] of poolById()) {
        if (!members.has(id)) members.set(id, channel);
      }
      for (const [id, channel] of discoveredChannels()) {
        if (!members.has(id)) members.set(id, channel);
      }
      for (const channel of retainedChannels()) {
        if (!members.has(channel.id)) members.set(channel.id, channel);
      }
      return members;
      // Its inputs change on every live update and lookup; most leave every
      // record as it was, and then rows and sections need not be rebuilt.
    },
    undefined,
    {
      equals: (previous, next) =>
        previous.size === next.size &&
        [...next].every(([id, channel]) => previous.get(id) === channel),
    }
  );
  const channelById = (channelId: string) => membersById().get(channelId);

  /**
   * The next batch of an open section's unknown members while its loading row
   * is on screen, once the directory has settled, then each section on
   * screen. Discovery comes first: its members have no row at all, while a
   * section's rows already show a record and only wait for a fresher one.
   */
  function onScreenReferenceSlices(): ChannelWindowSlice[] {
    if (!Object.values(sectionRanges).some(Boolean)) return [];
    const loaded = loadedChannelIds();
    const isLoaded = (id: string) => id === '' || loaded.has(id);
    const sections = groupChannelRailSections(visibleRows());
    const slices: ChannelWindowSlice[] = [];
    for (const label of labels()) {
      const key: ChannelSectionKey = `label:${label.id}`;
      const range = sectionRanges[key];
      const rows = sections.get(key)?.rows;
      const status = rows?.findIndex((row) => row.kind === 'reference-status');
      if (!range || status === undefined || status < range.start) continue;
      if (status >= range.end || !directorySettled()) continue;
      const next = labelDiscoveryStatus(label);
      if (next?.kind !== 'next') continue;
      slices.push({ key: `unknown:${label.id}`, ids: next.ids });
    }
    for (const [key, section] of sections) {
      const range = sectionRanges[key];
      if (!range) continue;
      slices.push({
        key: `section:${key}`,
        ids: section.rows.map(sectionRowChannelId),
        range,
        isLoaded,
      });
    }
    return slices;
  }
  // The original rail lists every favorite and label member, which are joined
  // channels; the pool holds them once the directory fills. A member no list
  // holds has no row until it is looked up, so the rail looks up, up to the
  // window's caps, the open favorites (rendered whole) and the members of
  // each open label with a row on screen in an open Team channels section; a
  // collapsed section shows only its heading and looks up nothing.
  function legacyReferenceSlices(): ChannelWindowSlice[] {
    const loaded = loadedChannelIds();
    const pool = poolById();
    const isLoaded = (id: string) => loaded.has(id) || pool.has(id);
    const slices: ChannelWindowSlice[] = [];
    if (state.expandedGroups.favorites) {
      slices.push({ key: 'favorites', ids: favoriteChannelIds(), isLoaded });
    }
    // The section reports its rows once laid out, after the rows are built.
    const range = sectionRanges.team_channels;
    if (!state.expandedGroups.team_channels || !range) return slices;
    const onScreen = new Set(
      channelSectionRows()
        .slice(range.start, range.end)
        .map((row) => (row.kind === 'label' ? row.label.id : row.labelId))
    );
    for (const label of labels()) {
      if (state.collapsedLabels.includes(label.id)) continue;
      if (!onScreen.has(label.id)) continue;
      slices.push({
        key: `label:${label.id}`,
        ids: label.channelIds,
        isLoaded,
      });
    }
    return slices;
  }

  const favoriteChannels = createMemo(
    () => favoriteChannelIds().flatMap((id) => channelById(id) ?? []),
    undefined,
    { equals: arrayEquals }
  );
  const activityChannels = createMemo(
    () => {
      if (!sectionsEnabled()) return allChannels();
      return deduplicateChannels([allChannels(), favoriteChannels()]);
    },
    undefined,
    { equals: arrayEquals }
  );
  const channelActivity = useChannelRailActivity(
    activityChannels,
    channelCalls,
    favoriteChannels
  );

  // Each open section walks its unknown members once, from a cursor that
  // only moves forward, and waits for Load more after a run of misses; a
  // closed section starts again when it opens. An Unread only section lists
  // what the unread projection holds, so it discovers nothing.
  const [discoveryExtensions, setDiscoveryExtensions] = createStore<
    Record<string, number>
  >({});
  const discoveryBudget = (labelId: string) =>
    memberDiscoveryBudget(discoveryExtensions[labelId] ?? 0);
  const discoverySources = createMemo((): MemberDiscoverySources => {
    const members = membersById();
    const unavailable = referenceWindow.unavailableIds();
    return {
      isKnown: (id) => members.has(id),
      isUnavailable: (id) => unavailable.has(id),
    };
  });
  const memberDiscoveries = createMemo<Record<string, MemberDiscovery>>(
    (previous) => {
      const sources = discoverySources();
      const next: Record<string, MemberDiscovery> = {};
      let changed = false;
      for (const label of labels()) {
        if (!discoversMembers(label)) continue;
        const before = previous[label.id];
        const after = advanceMemberDiscovery(
          before,
          label.channelIds,
          sources,
          discoveryBudget(label.id)
        );
        next[label.id] = after;
        if (after !== before) changed = true;
      }
      const same =
        !changed && Object.keys(next).length === Object.keys(previous).length;
      return same ? previous : next;
    },
    {}
  );
  const labelDiscoveryStatus = (label: ChannelLabel) => {
    const discovery = memberDiscoveries()[label.id];
    if (!discovery) return;
    return memberDiscoveryStatus(
      discovery,
      discoverySources(),
      discoveryBudget(label.id)
    );
  };
  const discoverMoreReferencedChannels = (section: ChannelSectionKey) => {
    if (!section.startsWith(LABEL_KEY_PREFIX)) return;
    const labelId = section.slice(LABEL_KEY_PREFIX.length);
    setDiscoveryExtensions(labelId, (extensions) => (extensions ?? 0) + 1);
  };

  const channelSectionRows = createMemo(
    () => {
      const build = sectionsEnabled()
        ? buildChannelSectionRows
        : buildOriginalChannelSectionRows;
      return build({
        labels: labels(),
        channels: deduplicateChannels([
          props.sources.team_channels.items(),
          labelledChannels(),
        ]),
        channelsById: membersById(),
        isLabelOpen: sectionsEnabled() ? () => true : isLabelOpen,
      });
    },
    undefined,
    { equals: deepEqual }
  );

  const labelUnreadCount = (label: ChannelLabel) => {
    const unread = channelActivity.unreadChannelIds();
    return filterChannelLabelMembers(label.channelIds, membersById()).filter(
      (id) => unread.has(id)
    ).length;
  };

  const referenceStatuses = createMemo(
    () => {
      const statuses: Partial<
        Record<ChannelSectionKey, ChannelReferenceStatus>
      > = {};
      if (!sectionsEnabled()) return statuses;
      const pending = referenceWindow.pendingIds();
      const failed = referenceWindow.failedIds();
      const unavailable = referenceWindow.unavailableIds();
      const members = membersById();
      const statusFor = (ids: readonly string[]) => {
        const missing = ids.filter((id) => !members.has(id));
        if (missing.some((id) => failed.has(id))) return 'error';
        if (missing.some((id) => pending.has(id) || !unavailable.has(id)))
          return 'loading';
      };
      if (state.expandedGroups.favorites) {
        // Favorite records already render their rows. Metadata enrichment cannot
        // promise another visible row, especially under the Unread-only filter.
        const status = statusFor(favoriteChannelIds());
        if (status === 'error') statuses.favorites = status;
      }
      // An open section with members nobody has looked up yet ends in a loading
      // row; while that row is on screen, the window looks up the next ones.
      // After a run of misses it ends in Load more instead.
      for (const label of labels()) {
        const next = labelDiscoveryStatus(label);
        if (!next || next.kind === 'done') continue;
        const key: ChannelSectionKey = `label:${label.id}`;
        if (next.kind === 'paused') statuses[key] = 'more';
        else statuses[key] = statusFor(next.ids);
      }
      return statuses;
    },
    undefined,
    { equals: deepEqual }
  );

  const unreadForCollapsedGroup = (
    group: 'team_channels' | 'channels' | 'direct_messages'
  ) => {
    if (group === 'direct_messages' && directMessageGroupListsUnread()) {
      return collapsedUnread();
    }

    if (
      state.expandedGroups[group] ||
      state.sectionPreferences[group]?.unreadWhenCollapsed === false
    ) {
      return [];
    }

    return collapsedUnread();
  };

  const isListedDirectMessage = (channel: ChannelEntity) =>
    channel.channelType === 'direct_message' &&
    (props.listedInChat?.(channel) ?? true);
  // Grouped, the section lists every joined DM, so each group is whole.
  const directMessages = createMemo(
    () => {
      const listed = deduplicateChannels([
        props.sources.direct_messages.items(),
        unreadForCollapsedGroup('direct_messages').filter(
          isListedDirectMessage
        ),
      ]);

      if (!directMessagesGrouped()) return listed;

      return withJoinedDirectMessages(
        listed,
        props.localChannels(),
        isListedDirectMessage,
        state.sortBy.direct_messages
      );
    },
    undefined,
    { equals: arrayEquals }
  );
  const directMessageGroupUnreadCount = (group: DirectMessageGroup) => {
    const unread = channelActivity.unreadChannelIds();
    return directMessages().filter(
      (channel) =>
        unread.has(channel.id) && channelDirectMessageGroup(channel) === group
    ).length;
  };

  const buildVisibleRows = (): ChannelRailRow[] => {
    if (props.searchOpen) {
      return searchResults().map(
        (channel, localIndex): ChannelRailRow => ({
          kind: 'conversation',
          id: rowKeyForChannel(channel.id),
          scope: 'search',
          localIndex,
          channel,
        })
      );
    }

    const items = {
      favorites: favorites().filter(
        (favorite) =>
          !sectionsEnabled() ||
          favorite.entityType !== 'channel' ||
          !referenceWindow.unavailableIds().has(favorite.entityId)
      ),
      team_channels: deduplicateChannels([
        props.sources.team_channels.items(),
        unreadForCollapsedGroup('team_channels').filter(
          (channel) => channel.channelType === 'team'
        ),
      ]),
      channels: deduplicateChannels([
        props.sources.channels.items(),
        unreadForCollapsedGroup('channels').filter(
          (channel) =>
            channel.channelType === 'public' ||
            channel.channelType === 'private'
        ),
      ]),
      direct_messages: directMessages(),
      recents: props.sources.recents.items(),
      threads: props.sources.threads.items(),
    };
    if (!sectionsEnabled()) {
      return buildOriginalChannelRailRows(
        tab(),
        state.expandedGroups,
        items,
        channelSectionRows()
      );
    }
    return buildChannelRailRows(
      tab(),
      state.expandedGroups,
      items,
      channelSectionRows(),
      {
        preferences: state.sectionPreferences,
        isLabelOpen,
        directMessageGroupOf: directMessagesGrouped()
          ? channelDirectMessageGroup
          : undefined,
        isDirectMessageGroupOpen,
        order: state.sectionOrder,
        channelById,
        unreadChannelIds: channelActivity.unreadOrMentionedChannelIds(),
        referenceStatuses: referenceStatuses(),
      }
    );
  };
  // Live updates rebuild the rows outside any load, so each rebuild records
  // a span with how many rows it made anew.
  const visibleRows = createMemo<readonly ChannelRailRow[]>((previous) => {
    const span = Telemetry.span('channels.sidebar.build_rows', {
      sampling: 'perf',
    });
    try {
      const rows = keepUnchangedRows(previous, buildVisibleRows());
      span.setAttr('channels.sidebar.rows', rows.length);
      // Grouped Direct messages: how many DMs each group lists, whether shown.
      span.setAttr(
        'channels.sidebar.dm_grouped',
        directMessagesGrouped() ? 1 : 0
      );
      if (directMessagesGrouped()) {
        let team = 0;
        let external = 0;
        for (const channel of directMessages()) {
          const group = channelDirectMessageGroup(channel);
          if (group === 'team') team += 1;
          else if (group === 'external') external += 1;
        }
        span.setAttr('channels.sidebar.dm_team', team);
        span.setAttr('channels.sidebar.dm_external', external);
      }
      if (rows === previous) {
        span.setAttr('channels.sidebar.rows_changed', 0);
      } else {
        const kept = new Set(previous);
        span.setAttr(
          'channels.sidebar.rows_changed',
          rows.filter((row) => !kept.has(row)).length
        );
      }
      return rows;
    } catch (error) {
      span.error(error);
      throw error;
    } finally {
      span.end();
    }
  }, []);

  const initialSelectedChannelId = selectedChannel()?.id;
  const list = withSplitPanelOwner(listOwnedSlotName('controller'), () =>
    createListController<ChannelRailRow, ChannelRailActivationMetadata>({
      items: visibleRows,
      getKey: (row) => row.id,
      isSelectable: () => false,
      isNavigable: (row) =>
        row.kind !== 'status' && row.kind !== 'reference-status',
      initialFocusKey: visibleRows().find(
        (row) =>
          row.kind === 'conversation' &&
          row.channel.id === initialSelectedChannelId
      )?.id,
      onActivate: ({ item, metadata, reason }) => {
        activation++;
        previewAfterNavigation.clear();
        const openInNewSplit =
          metadata?.newSplit === true || metadata?.event?.shiftKey === true;
        if (item.kind === 'status' || item.kind === 'reference-status') return;

        if (item.kind === 'all-threads') {
          setThreadsChannelId(undefined);
          return;
        }

        // In the Threads tab, conversation rows (including search results)
        // filter the thread list; they open only into a new split.
        if (item.kind === 'conversation' && tab() === 'threads') {
          if (openInNewSplit) activateChannel(item.channel, true);
          else setThreadsChannelId(item.channel.id);
          return;
        }

        if (item.kind === 'section') {
          setGroupOpen(item.group, !state.expandedGroups[item.group]);
          return;
        }

        if (item.kind === 'label') {
          setLabelOpen(item.label.id, !isLabelOpen(item.label.id));
          return;
        }

        if (item.kind === 'direct-message-group') {
          setDirectMessageGroupOpen(
            item.directMessageGroup,
            !isDirectMessageGroupOpen(item.directMessageGroup)
          );
          return;
        }

        if (
          item.kind === 'favorite' &&
          item.favorite.entityType !== 'channel'
        ) {
          layout.openWithSplit(favoriteSplitContent(item.favorite), {
            preferNewSplit: openInNewSplit,
            referredFrom: 'channels',
          });
          return;
        }

        const channelId =
          item.kind === 'favorite' ? item.favorite.entityId : item.channel.id;

        const channel =
          item.kind === 'conversation' ? item.channel : channelById(channelId);
        const focusComposer = reason === 'keyboard';
        if (channel) activateChannel(channel, openInNewSplit, focusComposer);
        else {
          const request = ++activation;
          if (openInNewSplit) {
            fireAndForget(
              selectHydratedChannel(
                fetchChannelSelectionById(channelId),
                request,
                channelId,
                true
              ),
              'channels-view'
            );
          } else
            setSelectedChannel(
              { type: 'channel', id: channelId },
              { focusComposer }
            );
        }
      },
    })
  );

  const scrollHandle: ListScrollHandle = {
    scrollToIndex: (index, options) => {
      const row = list.items.at(index);
      if (!row) return;
      if (sectionsEnabled() && !props.searchOpen) {
        browseScrollHandle()?.scrollToIndex(index, options);
        return;
      }

      if (row.kind === 'conversation' || row.kind === 'label') {
        const virtualizer =
          virtualizers()[row.kind === 'label' ? 'team_channels' : row.scope];
        if (virtualizer) {
          virtualizer.scrollToIndex(row.localIndex, options);
          return;
        }
      }

      const element = document.getElementById(domIdForRow(listDomId, row.id));
      let scrollRoot: HTMLDivElement | undefined;

      if (props.searchOpen) {
        scrollRoot = listRoot();
      } else if (row.kind === 'favorite') {
        scrollRoot = sectionScrollRoots().favorites;
      } else if (row.kind === 'conversation' && row.group) {
        scrollRoot = sectionScrollRoots()[row.group];
      } else if (tab() === 'recents') {
        scrollRoot = listRoot();
      } else if (tab() === 'threads') {
        scrollRoot = sectionScrollRoots().threads;
      }

      if (!element || !scrollRoot) {
        return;
      }

      const elementBounds = element.getBoundingClientRect();
      const scrollBounds = scrollRoot.getBoundingClientRect();
      if (elementBounds.top < scrollBounds.top) {
        scrollRoot.scrollTop -= scrollBounds.top - elementBounds.top;
      } else if (elementBounds.bottom > scrollBounds.bottom) {
        scrollRoot.scrollTop += elementBounds.bottom - scrollBounds.bottom;
      }
    },
  };

  const scrollScopeToSelectedOrStart = (scope: ChannelsQueryScope) => {
    const rendered =
      scope === 'team_channels'
        ? channelSectionRows().map((row) =>
            row.kind === 'conversation' ? row.channel.id : undefined
          )
        : props.sources[scope].items().map((channel) => channel.id);

    const selectedIndex = rendered.indexOf(selectedChannel()?.id ?? '');

    const targetIndex = selectedIndex >= 0 ? selectedIndex : 0;
    const virtualizer = virtualizers()[scope];

    if (virtualizer && rendered.length > 0) {
      virtualizer.scrollToIndex(targetIndex, {
        align: selectedIndex >= 0 ? 'nearest' : 'start',
      });
      return;
    }

    const scrollRoot =
      scope === 'recents' ? listRoot() : sectionScrollRoots()[scope];
    if (scrollRoot?.isConnected) scrollRoot.scrollTop = 0;
  };

  const scrollThreadsToSelectedOrStart = () => {
    const items = props.sources.threads.items();
    const selectedIndex = items.findIndex(
      (channel) => channel.id === threadsChannelId()
    );
    const virtualizer = virtualizers().threads;
    if (!virtualizer || items.length === 0) return;

    virtualizer.scrollToIndex(selectedIndex >= 0 ? selectedIndex : 0, {
      align: selectedIndex >= 0 ? 'nearest' : 'start',
    });
  };

  const scrollSearchToSelectedOrStart = () => {
    const items = searchResults();

    const selectedIndex = items.findIndex(
      (channel) => channel.id === selectedChannel()?.id
    );

    const virtualizer = virtualizers().search;
    if (!virtualizer || items.length === 0) return;

    virtualizer.scrollToIndex(selectedIndex >= 0 ? selectedIndex : 0, {
      align: selectedIndex >= 0 ? 'nearest' : 'start',
    });
  };

  const scrollFavoritesToSelectedOrStart = () => {
    const scrollRoot = sectionScrollRoots().favorites;
    if (!scrollRoot?.isConnected) return;
    scrollRoot.scrollTop = 0;
    const favorite = favorites().find(
      (item) =>
        item.entityType === 'channel' && item.entityId === selectedChannel()?.id
    );
    if (!favorite) return;
    const element = document.getElementById(
      domIdForRow(listDomId, rowKeyForFavorite(favorite))
    );
    if (!element) return;
    scrollRoot.scrollTop += Math.max(
      0,
      element.getBoundingClientRect().bottom -
        scrollRoot.getBoundingClientRect().bottom
    );
  };
  createEffect(() => {
    if (!restoreListScroll()) return;

    const searchOpen = props.searchOpen;
    let sourcesReady: boolean;

    if (searchOpen) {
      sourcesReady = !props.sources.search.isLoading();
    } else if (tab() === 'recents') {
      sourcesReady = !props.sources.recents.isLoading();
    } else if (tab() === 'threads') {
      sourcesReady = !props.sources.threads.isLoading();
    } else {
      sourcesReady = BROWSE_QUERY_SCOPES.every(
        (scope) => !props.sources[scope].isLoading()
      );
    }

    if (!sourcesReady) {
      return;
    }

    const frame = requestAnimationFrame(() => {
      if (props.searchOpen !== searchOpen) return;

      if (searchOpen) {
        scrollSearchToSelectedOrStart();
      } else if (tab() === 'recents') {
        scrollScopeToSelectedOrStart('recents');
      } else if (tab() === 'threads') {
        scrollThreadsToSelectedOrStart();
      } else {
        if (sectionsEnabled()) {
          const selectedIndex = visibleRows().findIndex(
            (row) =>
              (row.kind === 'conversation' &&
                row.channel.id === selectedChannel()?.id) ||
              (row.kind === 'favorite' &&
                row.favorite.entityId === selectedChannel()?.id)
          );
          browseScrollHandle()?.scrollToIndex(Math.max(selectedIndex, 0), {
            align: selectedIndex >= 0 ? 'nearest' : 'start',
          });
        } else {
          scrollFavoritesToSelectedOrStart();
          for (const scope of BROWSE_QUERY_SCOPES)
            scrollScopeToSelectedOrStart(scope);
        }
      }
      setRestoreListScroll(false);
    });
    onCleanup(() => cancelAnimationFrame(frame));
  });

  useViewControlHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: panel.isPanelActive,
    search: {
      description: 'Search channels and direct messages',
      run: () => {
        openSearch();
        return true;
      },
    },
  });

  withSplitPanelOwner(listOwnedSlotName('navigation-hotkeys'), () =>
    useListInteractions({
      controller: list,
      scopeId: panel.splitHotkeyScope,
      scrollHandle: () => scrollHandle,
      enabled: panel.isPanelActive,
      element: listRoot,
      conditions: {
        open: () =>
          !document.activeElement?.closest('[data-live-calls-sidebar]'),
      },
      navigation: {
        onBeforeMove: ({ direction, current }) => {
          if (props.searchOpen) return true;

          const row = current?.item;

          if (direction !== 1 || !row) {
            return true;
          }

          let scope: ChannelsSourceScope | undefined;

          if (sectionsEnabled()) {
            scope = getChannelRailPaginationScope(
              row,
              visibleRows(),
              state.expandedGroups
            );
          } else if (row.kind === 'conversation') {
            const sourceLength =
              row.scope === 'team_channels'
                ? channelSectionRows().length
                : props.sources[row.scope].items().length;

            if (row.localIndex >= sourceLength - 1) {
              scope = row.scope;
            }
          }

          if (!scope) {
            return true;
          }

          const source = props.sources[scope];

          if (!source.isLoadingMore()) {
            if (!source.hasMore()) return true;
            fireAndForget(source.loadMore(), 'channels-view');
          }

          if (row.kind === 'conversation' && scope === 'direct_messages') {
            requestAnimationFrame(() => {
              const scrollRoot = sectionScrollRoots().direct_messages;
              const element = document.getElementById(
                domIdForRow(listDomId, row.id)
              );
              if (!scrollRoot || !element) return;

              const scrollBounds = scrollRoot.getBoundingClientRect();
              const elementBounds = element.getBoundingClientRect();
              const previewOffset = Math.max(
                0,
                Math.min(
                  DM_LOADING_PREVIEW_OFFSET,
                  scrollBounds.height - elementBounds.height
                )
              );
              scrollRoot.scrollTop += Math.max(
                0,
                elementBounds.bottom + previewOffset - scrollBounds.bottom
              );
            });
          }

          return false;
        },
        onNavigate: (event) => {
          activation++;
          listRoot()?.focus({ preventScroll: true });
          previewAfterNavigation.clear();

          const row = event.result?.item;
          if (tab() === 'threads') {
            if (row?.kind === 'all-threads') setThreadsChannelId(undefined);
            else if (row?.kind === 'conversation')
              setThreadsChannelId(row.channel.id);
          } else if (shell.aside.fillsShell()) {
            // A rail filling a narrow split opens a conversation on Enter,
            // not on every move, which would hide the rail under the cursor.
          } else if (row?.kind === 'conversation') {
            previewAfterNavigation(row.channel);
          } else if (
            row?.kind === 'favorite' &&
            row.favorite.entityType === 'channel'
          ) {
            previewAfterNavigation({
              type: 'channel',
              id: row.favorite.entityId,
            });
          }
        },
      },
      activation: {
        createMetadata: (intent) => ({ newSplit: intent === 'alternate' }),
        alternateDescription: 'Open in new split',
      },
      // Labels and Direct messages groups disclose like sections: `h`/`l` on
      // their heading or one of their channels collapse or expand them;
      // anywhere else, the section.
      disclosure: {
        isHeader: (row) =>
          row.kind === 'section' ||
          row.kind === 'label' ||
          row.kind === 'direct-message-group',
        getKey: (row) => {
          if (row.kind === 'label' || row.kind === 'direct-message-group') {
            return row.id;
          }
          if (row.kind === 'conversation' && row.labelId) {
            return rowKeyForLabel(row.labelId);
          }
          // A group's heading shows only while Direct messages is open.
          if (
            row.kind === 'conversation' &&
            row.directMessageGroup &&
            state.expandedGroups.direct_messages
          ) {
            return rowKeyForDirectMessageGroup(row.directMessageGroup);
          }
          return row.group;
        },
        isExpanded: (key) => {
          const group = directMessageGroupForKey(key);
          if (group) return isDirectMessageGroupOpen(group);
          return key.startsWith(LABEL_KEY_PREFIX)
            ? isLabelOpen(key.slice(LABEL_KEY_PREFIX.length))
            : state.expandedGroups[key as ChannelsRailSection];
        },
        setExpanded: (key, expanded) => {
          const group = directMessageGroupForKey(key);
          if (group) return setDirectMessageGroupOpen(group, expanded);
          return key.startsWith(LABEL_KEY_PREFIX)
            ? setLabelOpen(key.slice(LABEL_KEY_PREFIX.length), expanded)
            : setGroupOpen(key as ChannelsRailSection, expanded);
        },
        getFocusKey: (key) => {
          if (directMessageGroupForKey(key)) return key;
          return key.startsWith(LABEL_KEY_PREFIX)
            ? rowKeyForLabel(key.slice(LABEL_KEY_PREFIX.length))
            : rowKeyForSection(key as ChannelsRailSection);
        },
      },
    })
  );

  const jumpToSection = (offset: 1 | -1) => {
    const headers = list.items
      .all()
      .filter((row) => row.kind === 'section' || row.kind === 'label');
    const current = list.focus.item();
    let currentKey = current?.id;

    if (current?.kind === 'label' || current?.kind === 'section') {
      currentKey = current.id;
    } else if (current?.kind === 'conversation' && current.labelId) {
      currentKey = rowKeyForLabel(current.labelId);
    } else if (current?.group) {
      currentKey = rowKeyForSection(current.group);
    }

    const currentIndex = headers.findIndex((row) => row.id === currentKey);
    const origin = currentIndex === -1 ? (offset === 1 ? -1 : 0) : currentIndex;
    const nextIndex = (origin + offset + headers.length) % headers.length;
    const next = headers[nextIndex];
    if (!next) return false;
    const result = list.focus.set(next.id, { reason: 'keyboard' });
    if (!result) return false;

    listRoot()?.focus({ preventScroll: true });
    scrollHandle.scrollToIndex(result.index);
    return true;
  };

  const rowChannelId = (row: ChannelRailRow | undefined) => {
    if (row?.kind === 'conversation') return row.channel.id;
    if (row?.kind === 'favorite' && row.favorite.entityType === 'channel')
      return row.favorite.entityId;
  };

  // Esc from the open conversation returns to its row: the one it was opened
  // from, or its first row when it arrived from elsewhere (Cmd+K, a link).
  // A collapsed sidebar opens for it. A narrow split shows the sidebar and
  // the conversation in turns, so Esc stays with the split there.
  registerRailRowFocus((channelId) => {
    const root = listRoot();
    if (!root?.isConnected) return false;
    if (shell.aside.isCollapsed()) {
      if (!shell.aside.canCollapse()) return false;
      shell.aside.expand();
    }
    if (rowChannelId(list.focus.item()) !== channelId) {
      const row = visibleRows().find((row) => rowChannelId(row) === channelId);
      const result = row && list.focus.set(row.id, { reason: 'keyboard' });
      if (result) scrollHandle.scrollToIndex(result.index);
    }
    root.focus({ preventScroll: true });
    return true;
  });

  const sectionHotkeys = createHotkeyGroup();
  const sectionHotkeysEnabled = () =>
    panel.isPanelActive() && !props.searchOpen && tab() === 'browse';

  registerHotkey({
    hotkey: ']',
    scopeId: panel.splitHotkeyScope,
    description: 'Next channel section',
    condition: sectionHotkeysEnabled,
    keyDownHandler: () => jumpToSection(1),
  }).withGroup(sectionHotkeys);
  registerHotkey({
    hotkey: '[',
    scopeId: panel.splitHotkeyScope,
    description: 'Previous channel section',
    condition: sectionHotkeysEnabled,
    keyDownHandler: () => jumpToSection(-1),
  }).withGroup(sectionHotkeys);
  onCleanup(() => sectionHotkeys.dispose());

  const activateRow = (rowId: ChannelRailRow['id'], event?: MouseEvent) => {
    list.activate.key(rowId, {
      reason: 'pointer',
      metadata: event ? { event } : undefined,
    });
  };

  // A mouse press reaches the server before the click that opens its channel.
  // Touch presses also start scrolls, which would fetch every row they cross.
  const prefetchRow = (rowId: ChannelRailRow['id'], event: PointerEvent) => {
    if (event.pointerType !== 'mouse' || event.button !== 0) return;
    // Threads-tab rows filter the thread list in place.
    if (tab() === 'threads') return;
    const row = visibleRows().find((row) => row.id === rowId);
    if (row?.kind === 'conversation') {
      // A message target loads around that message instead.
      if (!row.channel.target) prefetchLatestChannelMessages(row.channel.id);
    } else if (
      row?.kind === 'favorite' &&
      row.favorite.entityType === 'channel'
    ) {
      prefetchLatestChannelMessages(row.favorite.entityId);
    }
  };

  const [createdSection, setCreatedSection] = createSignal<{
    id: string;
    actorId: string | undefined;
  }>();
  createEffect(() => {
    const request = createdSection();
    if (!request) return;
    if (request.actorId !== userId()) {
      setCreatedSection(undefined);
      return;
    }
    const id = request.id;
    const handle = browseScrollHandle();
    if (!handle || props.searchOpen || tab() !== 'browse') return;
    const index = visibleRows().findIndex(
      (row) => row.id === rowKeyForLabel(id)
    );
    if (index < 0) return;
    list.focus.set(rowKeyForLabel(id), { reason: 'programmatic' });
    handle.scrollToIndex(index, { align: 'nearest' });
    setCreatedSection(undefined);
  });
  const {
    createLabel,
    canEditSection,
    canChangeSectionScope,
    updateSection,
    createSmartTag,
    renameLabel,
    deleteLabel,
    setChannelLabel,
    addChannelsToLabel,
    addLabelChannels,
    markLabelRead,
    canLabelChannelId,
    labelChannelById,
  } = useChannelLabelActions({
    sectionsEnabled,
    channelTagsEnabled,
    labelsAvailable,
    labelsUnavailableReason,
    sharedLabels,
    teamId: () =>
      !labelsQuery.isPending
        ? (labelsQuery.data?.teamId ?? undefined)
        : undefined,
    labels,
    channelsById: membersById,
    searchResults,
    labelDialogOwner,
    setGroupOpen,
    setLabelOpen,
    onSectionCreated: (id) => {
      closeSearch();
      setTab('browse');
      setRestoreListScroll(false);
      const key = rowKeyForLabel(id);
      const order = visibleRows().flatMap((row) => {
        if (row.kind === 'section') return [row.group];
        if (row.kind === 'label' && row.id !== key) return [row.id];
        return [];
      });
      const insertion = order.indexOf('channels');
      order.splice(insertion < 0 ? order.length : insertion, 0, key);
      setSectionOrder(order);
      setCreatedSection({ id, actorId: userId() });
    },
  });

  const {
    markSectionRead,
    muteSection,
    snoozeSection,
    sectionNotificationsDisabled,
  } = useChannelSectionNotifications({
    enabled: sectionsEnabled,
    labelsAvailable: () => !channelTagsEnabled() || labelsAvailable(),
    labels,
    favorites,
    dialogOwner: labelDialogOwner,
    directMessageGroupOf,
  });
  // Each row's notification view reads this; build it once per change.
  const favoriteChannelIdSet = createMemo(() => new Set(favoriteChannelIds()));
  const channelNotifications = createChannelNotificationSettings({
    labels,
    resolveConflictChannels: true,
    channelById,
    // A complete directory holds every joined channel; a filling one reads
    // them whole.
    readJoinedChannels: async (signal) =>
      directory.complete()
        ? directory.channels()
        : directory.readComplete(signal),
    favoriteChannelIds: favoriteChannelIdSet,
  });

  // Drops are resolved here rather than per row so a channel dragged from
  // anywhere in the section lands the same way.
  const [dndState, dndActions] = useDragDropContext() ?? [];
  const canDropOnChannel = (sourceId: string, targetId: string) =>
    sourceId !== targetId && canLabelChannelId(targetId);
  // The highlight follows the whole target (a label with all its rows), not
  // the row under the cursor, so rows read this instead of their own state.
  const activeDropTarget = (): ChannelLabelDropTarget | undefined => {
    if (!channelTagsEnabled()) {
      return undefined;
    }

    const drag = dndState?.active.draggable?.data as
      | ChannelLabelDragData
      | undefined;

    if (drag?.dragType !== 'channel-label' || drag.dndScope !== listDomId) {
      return undefined;
    }

    if (!canLabelChannelId(drag.channelId)) {
      return undefined;
    }

    const drop = dndState?.active.droppable?.data as
      | ChannelLabelDropData
      | undefined;

    if (
      drop?.dragType !== 'channel-label-target' ||
      drop.dndScope !== listDomId
    ) {
      return undefined;
    }

    if (drop.target.kind === 'smart-tag') {
      return undefined;
    }

    if (
      drop.target.kind === 'channel' &&
      !canDropOnChannel(drag.channelId, drop.target.channelId)
    ) {
      return undefined;
    }

    if (drop.target.kind === 'label') {
      const labelId = drop.target.labelId;
      const label = labels().find((label) => label.id === labelId);

      if (
        !label ||
        !canAssignChannel(labelChannelById(drag.channelId), label)
      ) {
        return undefined;
      }
    }

    if (drop.target.kind === 'label' && drop.target.labelId === drag.labelId) {
      return undefined;
    }

    if (drop.target.kind === 'unlabelled' && !drag.labelId) {
      return undefined;
    }

    return drop.target;
  };

  dndActions?.onDragEnd(({ draggable, droppable }) => {
    if (!channelTagsEnabled()) {
      return;
    }

    const drag = draggable?.data as ChannelLabelDragData | undefined;

    if (drag?.dragType !== 'channel-label' || drag.dndScope !== listDomId) {
      return;
    }

    if (!canLabelChannelId(drag.channelId)) {
      return;
    }

    // With labels unavailable every target reports itself disabled, so the
    // drag ends on nothing; say why rather than silently doing nothing.
    if (!labelsAvailable()) {
      toast.failure(labelsUnavailableReason());
      return;
    }

    if (!droppable) {
      return;
    }

    const drop = droppable.data as ChannelLabelDropData | undefined;

    if (
      drop?.dragType !== 'channel-label-target' ||
      drop.dndScope !== listDomId
    ) {
      return;
    }

    const target = drop.target;

    if (target.kind === 'smart-tag') {
      return;
    }

    if (target.kind === 'label') {
      if (drag.labelId !== target.labelId) {
        setChannelLabel(drag.channelId, target.labelId);
      }

      return;
    }

    if (target.kind === 'unlabelled') {
      if (drag.labelId) {
        setChannelLabel(drag.channelId, undefined, drag.labelId);
      }

      return;
    }

    if (!canDropOnChannel(drag.channelId, target.channelId)) {
      return;
    }

    // Dragging a labelled channel onto the plain list takes it out of its
    // label; dropping one plain channel on another starts a label with both.
    if (drag.labelId) {
      setChannelLabel(drag.channelId, undefined, drag.labelId);
      return;
    }

    fireAndForget(
      createLabel([drag.channelId, target.channelId]),
      'channels-view'
    );
  });

  const registerVirtualizer = (
    scope: ChannelsSourceScope,
    handle: ListScrollHandle
  ) => {
    setVirtualizers((current) => ({ ...current, [scope]: handle }));

    return () => {
      setVirtualizers((current) => {
        if (current[scope] !== handle) return current;

        const next = { ...current };
        delete next[scope];
        return next;
      });
    };
  };

  const rail: ChannelsRailContext = {
    railId: listDomId,
    list,
    focusList: () => listRoot()?.focus({ preventScroll: true }),
    sectionsEnabled,
    tab,
    selectTab,
    sources: props.sources,
    favorites,
    channelById,
    selectedChannel,
    threadsEnabled,
    threadsChannelId,
    isGroupOpen: (group) => state.expandedGroups[group],
    toggleGroup: (group) => setGroupOpen(group, !state.expandedGroups[group]),
    channelTagsEnabled,
    labels,
    labelsAvailable,
    labelsUnavailableReason,
    labelsFailed,
    retryLabels: async () => {
      await Promise.all([
        labelsQuery.refetch(),
        ...(sectionsEnabled() ? [personalLabelsQuery.refetch()] : []),
      ]);
    },
    retryReferencedChannels: referenceWindow.retry,
    discoverMoreReferencedChannels,
    reportSectionRange,
    reportSectionOnScreen,
    isLabelOpen,
    toggleLabel: (labelId) => setLabelOpen(labelId, !isLabelOpen(labelId)),
    isDirectMessageGroupOpen,
    toggleDirectMessageGroup: (group) =>
      setDirectMessageGroupOpen(group, !isDirectMessageGroupOpen(group)),
    directMessageGroupUnreadCount,
    directMessageGroupOf,
    directMessagesGrouped,
    channelSectionRows,
    labelUnreadCount,
    createLabel,
    updateSection,
    createSmartTag,
    editSmartTag: renameLabel,
    canShareSections: () => sharedLabels(),
    canEditSection,
    canChangeSectionScope,
    addChannelsToLabel,
    addLabelChannels,
    renameLabel,
    deleteLabel,
    setChannelLabel,
    activeDropTarget,
    markLabelRead,
    markSectionRead,
    muteSection,
    snoozeSection,
    sectionNotificationsDisabled,
    channelNotifications,
    sortBy: (group) => state.sortBy[group],
    setSortBy,
    sectionOrder: () => state.sectionOrder,
    setSectionOrder,
    sectionPreferences: (section) => {
      // A Direct messages group starts from the section's sort and display
      // choices; the height belongs to the section alone.
      if (isDirectMessageGroupKey(section)) {
        const parent = state.sectionPreferences.direct_messages;
        return {
          sort: parent?.sort ?? state.sortBy.direct_messages,
          unreadOnly: parent?.unreadOnly,
          unreadWhenCollapsed: parent?.unreadWhenCollapsed,
          ...state.sectionPreferences[section],
        };
      }

      let sort: ChannelSectionPreferences['sort'];

      if (
        section === 'team_channels' ||
        section === 'channels' ||
        section === 'direct_messages'
      ) {
        sort = state.sortBy[section];
      } else if (section === 'favorites') {
        sort = 'manual';
      } else {
        sort = 'name';
      }

      return { sort, ...state.sectionPreferences[section] };
    },
    setSectionPreferences: (section, preferences) => {
      if (
        preferences.sort &&
        preferences.sort !== 'name' &&
        preferences.sort !== 'manual' &&
        (section === 'team_channels' ||
          section === 'channels' ||
          section === 'direct_messages')
      ) {
        setSortBy(section, preferences.sort);
      }
      setSectionPreferences(section, preferences);
    },
    registerRootRef: setListRoot,
    activateRow,
    prefetchRow,
    registerScrollRef: (group, element) => {
      setSectionScrollRoots((current) => ({
        ...current,
        [group]: element,
      }));
    },
    registerBrowseScrollHandle: (handle) => {
      setBrowseScrollHandle(handle);
      return () => {
        if (browseScrollHandle() === handle) {
          setBrowseScrollHandle(undefined);
        }
      };
    },
    registerVirtualizer,
    channelActivity,
  };

  const search = {
    isOpen: () => props.searchOpen,
    query: searchQuery,
    results: searchResults,
    isLoading: searchLoading,
    error: searchError,
    open: openSearch,
    close: closeSearch,
    setQuery: setSearchQuery,
    registerInput: (element: HTMLInputElement) => {
      searchInput = element;
    },
    focusResults: () => listRoot()?.focus({ preventScroll: true }),
    // A conversation beside the rail can list its own rows (its calls).
    hasResults: () => searchResults().length > 0,
    retry: retrySearch,
  };

  return (
    <ChannelsRailProvider value={rail}>
      <aside
        aria-label="Chat navigation"
        class="flex size-full min-h-0 flex-col gap-3 bg-panel"
      >
        <Show
          when={sectionsEnabled()}
          fallback={<ExpandedChannelsRail search={search} />}
        >
          <NextChannelsRail search={search} />
        </Show>
      </aside>
    </ChannelsRailProvider>
  );
}
