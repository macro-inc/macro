import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { deepEqual } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  isMentionsOnlyItem,
  isMutedItem,
  muteItemForRef,
} from '@entity/utils/notification';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { type Accessor, createMemo, createSignal, onCleanup } from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';
import type { ChannelsSourceScope } from '../../../queries';
import type { ChannelsGroup, ChannelsQueryScope } from '../../../types';
import {
  type ChannelRailRow,
  domIdForRow,
  rowKeyForChannel,
  rowKeyForFavorite,
  rowKeyForLabel,
  rowKeyForSection,
  useChannelsRail,
} from '../ChannelsRailContext';

const LOAD_MORE_THRESHOLD = 300;

/**
 * Every section holding the channel is muted. With channel Notification
 * Settings the row shows only mute; its settings get no indicator.
 */
function mutedBySections(
  rail: ReturnType<typeof useChannelsRail>,
  channelId: string,
  record: { channelType: string } | undefined
): boolean {
  const settings = rail.channelNotifications;
  if (!settings.enabled()) return false;
  // Until its record resolves, the channel's built-in section is unknown,
  // and its other sections alone could read as all muted.
  if (!record) return false;
  return settings.channel(channelId, record.channelType).mutedBySections;
}

/**
 * The channel's type once its record resolves, read only for channel
 * Notification Settings. Records change with every message; the row's state
 * reads only the type, so it reruns when that does.
 */
function useChannelRecordType(
  rail: ReturnType<typeof useChannelsRail>,
  channelId: Accessor<string>
) {
  return createMemo(
    () => {
      if (!rail.channelNotifications.enabled()) return undefined;
      const channel = rail.channelById(channelId());
      return channel ? { channelType: channel.channelType } : undefined;
    },
    undefined,
    { equals: deepEqual }
  );
}

export function useChannelRailItemState(
  channelId: Accessor<string>,
  /** The row this item renders as; defaults to the channel's own row. */
  rowKey: Accessor<ChannelRailRow['id']> = () => rowKeyForChannel(channelId())
) {
  const rail = useChannelsRail();
  const notificationSource = useGlobalNotificationSource();
  const record = useChannelRecordType(rail, channelId);

  // Rerun on every live update; a row's own state rarely changes, so keep the
  // previous state then and leave the row's bindings alone.
  return createMemo(
    () => {
      const id = channelId();
      const rowId = rowKey();

      return {
        domId: domIdForRow(rail.railId, rowId),
        selected:
          rail.tab() === 'threads'
            ? rail.threadsChannelId() === id
            : rail.selectedChannel()?.id === id,
        focused: rail.list.focus.key() === rowId,
        muted:
          isMutedItem(notificationSource.mutePreferences(), {
            item_id: id,
            item_type: 'channel',
          }) || mutedBySections(rail, id, record()),
        mentionsOnly:
          !rail.channelNotifications.enabled() &&
          isMentionsOnlyItem(notificationSource.mutePreferences(), {
            item_id: id,
            item_type: 'channel',
          }),
        unread: rail.channelActivity.unreadChannelIds().has(id),
        mentions: rail.channelActivity.mentionCount(id),
        callStatus: rail.channelActivity.callStatuses().get(id),
        incomingCallId: rail.channelActivity.incomingCallIds().get(id),
      };
    },
    undefined,
    { equals: deepEqual }
  );
}

export function useChannelRailFavoriteItemState(favorite: Accessor<Favorite>) {
  const rail = useChannelsRail();
  const notificationSource = useGlobalNotificationSource();
  const record = useChannelRecordType(rail, () => favorite().entityId);

  return createMemo(
    () => {
      const current = favorite();
      const rowId = rowKeyForFavorite(current);
      const muteItem = muteItemForRef({
        id: current.entityId,
        type: current.entityType,
      });

      return {
        domId: domIdForRow(rail.railId, rowId),
        selected:
          current.entityType === 'channel' &&
          rail.selectedChannel()?.id === current.entityId,
        focused: rail.list.focus.key() === rowId,
        muted:
          (muteItem !== undefined &&
            isMutedItem(notificationSource.mutePreferences(), muteItem)) ||
          (current.entityType === 'channel' &&
            mutedBySections(rail, current.entityId, record())),
        mentionsOnly:
          !rail.channelNotifications.enabled() &&
          muteItem !== undefined &&
          isMentionsOnlyItem(notificationSource.mutePreferences(), muteItem),
        unread:
          current.entityType === 'channel' &&
          rail.channelActivity.unreadChannelIds().has(current.entityId),
        mentions:
          current.entityType === 'channel'
            ? rail.channelActivity.mentionCount(current.entityId)
            : 0,
      };
    },
    undefined,
    { equals: deepEqual }
  );
}

export function useChannelRailFavoritesState() {
  const rail = useChannelsRail();

  return createMemo(() => {
    const rowId = rowKeyForSection('favorites');

    return {
      items: rail.favorites(),
      open: rail.isGroupOpen('favorites'),
      focused: rail.list.focus.key() === rowId,
      containsFocus: rail.list.focus.item()?.group === 'favorites',
      domId: domIdForRow(rail.railId, rowId),
    };
  });
}

export function useChannelRailScopeState(
  scope: Accessor<ChannelsQueryScope | 'threads'>
) {
  const rail = useChannelsRail();

  return createMemo(() => {
    const currentScope = scope();
    const source = rail.sources[currentScope];
    const items =
      currentScope === 'direct_messages'
        ? rail.list.items
            .all()
            .flatMap((row) =>
              row.kind === 'conversation' && row.scope === currentScope
                ? [row.channel]
                : []
            )
        : source.items();
    // The Team channels section renders label headings between its channels,
    // so its virtualizer indexes come from those rows, not the source.
    const rows =
      currentScope === 'team_channels' ? rail.channelSectionRows() : undefined;
    const focusedRow = rail.list.focus.item();
    const focusedIndex =
      (focusedRow?.kind === 'conversation' &&
        focusedRow.scope === currentScope) ||
      (focusedRow?.kind === 'label' && currentScope === 'team_channels')
        ? focusedRow.localIndex
        : -1;
    const targetChannelId =
      currentScope === 'recents' || currentScope === 'threads'
        ? undefined
        : rail.channelActivity.targetChannelId(currentScope);
    const activityIndex =
      targetChannelId === undefined
        ? -1
        : rows
          ? rows.findIndex(
              (row) =>
                row.kind === 'conversation' &&
                row.channel.id === targetChannelId
            )
          : items.findIndex((channel) => channel.id === targetChannelId);
    const keepMounted = [...new Set([focusedIndex, activityIndex])].filter(
      (index) => index >= 0
    );

    return {
      items,
      rows,
      source,
      focusedIndex,
      activityIndex,
      keepMounted: keepMounted.length > 0 ? keepMounted : undefined,
    };
  });
}

export function useChannelRailVirtualizer(
  scope: Accessor<ChannelsSourceScope>
) {
  const rail = useChannelsRail();
  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();
  let unregister: (() => void) | undefined;

  const registerVirtualizer = (handle?: VirtualizerHandle) => {
    unregister?.();
    unregister = undefined;
    setVirtualizer(handle);

    if (handle) {
      unregister = rail.registerVirtualizer(scope(), handle);
    }
  };

  onCleanup(() => unregister?.());

  const loadMoreNearEnd = (offset?: number) => {
    const handle = virtualizer();
    if (!handle) return;

    const source = rail.sources[scope()];
    const distance =
      handle.scrollSize - handle.viewportSize - (offset ?? handle.scrollOffset);
    if (
      distance >= LOAD_MORE_THRESHOLD ||
      source.isLoadingMore() ||
      !source.hasMore()
    ) {
      return;
    }

    fireAndForget(source.loadMore(), 'channels-view');
  };

  return { registerVirtualizer, loadMoreNearEnd };
}

/** The All tab's list sections, top to bottom. */
export const CHANNEL_LIST_GROUPS: readonly ChannelsGroup[] = [
  'team_channels',
  'channels',
  'direct_messages',
];

export function useChannelRailSectionState(group: Accessor<ChannelsGroup>) {
  const rail = useChannelsRail();
  const scope = useChannelRailScopeState(group);
  const state = createMemo(() => {
    const section = group();
    const lastOpen = CHANNEL_LIST_GROUPS.findLast((candidate) =>
      rail.isGroupOpen(candidate)
    );
    const rowId = rowKeyForSection(section);
    const targetChannelId = rail.channelActivity.targetChannelId(section);

    return {
      ...scope(),
      open: rail.isGroupOpen(section),
      fillAvailable: lastOpen === section,
      focused: rail.list.focus.key() === rowId,
      containsFocus: rail.list.focus.item()?.group === section,
      domId: domIdForRow(rail.railId, rowId),
      unreadCount: rail.channelActivity.unreadCount(section),
      targetId:
        targetChannelId === undefined
          ? undefined
          : domIdForRow(rail.railId, rowKeyForChannel(targetChannelId)),
      label: rail.channelActivity.targetLabel(section),
    };
  });

  return { state };
}

export function useChannelRailLabelState(label: Accessor<ChannelLabel>) {
  const rail = useChannelsRail();

  return createMemo(
    () => {
      const current = label();
      const rowId = rowKeyForLabel(current.id);
      const focusedRow = rail.list.focus.item();

      return {
        domId: domIdForRow(rail.railId, rowId),
        open: rail.isLabelOpen(current.id),
        focused: rail.list.focus.key() === rowId,
        containsFocus:
          focusedRow?.kind === 'conversation' &&
          focusedRow.labelId === current.id,
        unreadCount: rail.labelUnreadCount(current),
      };
    },
    undefined,
    { equals: deepEqual }
  );
}
