import type { ChannelEntity } from '@entity';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { canLabelChannel } from '../../../core/channel-label-eligibility';
import { sortChannels } from '../../../core/channel-sort';
import {
  type ConversationActivity,
  isRecentConversation,
  showsInFocusedSection,
} from '../../../core/conversation-activity';
import type { ChannelsSourceScope } from '../../../queries';
import type {
  ChannelListSort,
  ChannelSectionKey,
  ChannelSectionPreferences,
  ChannelsGroup,
  ChannelsQueryScope,
  ChannelsRailSection,
  ChannelsTab,
} from '../../../types';
import {
  ALL_THREADS_ROW_ID,
  type ChannelRailRow,
  type ChannelReferenceStatus,
  type ChannelSectionRow,
  type InactiveConversationsStatus,
  rowKeyForChannel,
  rowKeyForFavorite,
  rowKeyForLabel,
} from '../ChannelsRailContext';

export type ChannelRailItemsByScope = Record<
  ChannelsQueryScope | 'threads',
  readonly ChannelEntity[]
> & {
  favorites: readonly Favorite[];
};

const compareChannelName = (left: ChannelEntity, right: ChannelEntity) =>
  left.name.localeCompare(right.name, undefined, { sensitivity: 'base' }) ||
  left.id.localeCompare(right.id);

/**
 * Lay out top-level custom sections with their visible channels in A→Z order.
 * Ungrouped channels remain available to the primary sections.
 * Labelled channels come from `channelsById` because the paginated source
 * may not have reached them yet; anything unlabelled comes from `channels`
 * in source order.
 */
export function buildChannelSectionRows(options: {
  labels: readonly ChannelLabel[];
  channels: readonly ChannelEntity[];
  channelsById: ReadonlyMap<string, ChannelEntity>;
  isLabelOpen: (labelId: string) => boolean;
}): ChannelSectionRow[] {
  const rows: ChannelSectionRow[] = [];
  const labelled = new Set<string>();

  for (const label of options.labels) {
    const visible = label.channelIds
      .map((id) => options.channelsById.get(id))
      .filter(
        (channel): channel is ChannelEntity =>
          channel !== undefined && canLabelChannel(channel, label)
      )
      .sort(compareChannelName);

    for (const channel of visible) {
      labelled.add(channel.id);
    }

    rows.push({ kind: 'label', label });

    if (!options.isLabelOpen(label.id)) continue;
    for (const channel of visible) {
      rows.push({ kind: 'conversation', channel, labelId: label.id });
    }
  }

  for (const channel of options.channels) {
    if (labelled.has(channel.id)) {
      continue;
    }

    rows.push({ kind: 'conversation', channel });
  }

  return rows;
}

type SectionOptions = {
  preferences: Partial<Record<ChannelSectionKey, ChannelSectionPreferences>>;
  order?: readonly ChannelSectionKey[];
  channelById: (id: string) => ChannelEntity | undefined;
  unreadChannelIds: ReadonlySet<string>;
  isLabelOpen?: (labelId: string) => boolean;
  /** Referenced-channel feedback; include custom sections only while expanded. */
  referenceStatuses?: Partial<
    Record<ChannelSectionKey, ChannelReferenceStatus>
  >;
  /**
   * Hide inactive and muted conversations in the built-in conversation
   * sections, unless a section's `hideInactive` preference is off. Absent,
   * every row shows.
   */
  activity?: ConversationActivity;
  /** The order each built-in section's source reads its pages in. */
  sourceSort?: Partial<Record<ChannelsGroup, ChannelListSort>>;
  /**
   * The last conversation each built-in section's source has loaded. A
   * section's rows can end with unread conversations from beyond its pages.
   */
  sourceTails?: Partial<Record<ChannelsGroup, ChannelEntity | undefined>>;
};

/** Whether a section reads further pages while it hides inactive rows. */
function inactivePaging(
  group: ChannelsGroup,
  activity: ConversationActivity,
  options: SectionOptions
): InactiveConversationsStatus['more'] {
  const sort = options.sourceSort?.[group] ?? 'updated_at';
  if (sort !== 'updated_at') return 'manual';

  // Pages come newest activity first, so once the last loaded conversation is
  // inactive, every later one is too.
  const last = options.sourceTails?.[group];
  if (!last) return 'auto';

  return isRecentConversation(last, activity.now) ? 'auto' : 'none';
}

/**
 * A section whose every loaded conversation is muted was muted as a whole
 * (older builds mute a section channel by channel), so muting hides none of
 * its rows.
 */
function mutedAsWhole(
  rows: readonly ChannelRailRow[],
  activity: ConversationActivity
): boolean {
  const conversations = rows.filter((row) => row.kind === 'conversation');
  return (
    conversations.length > 1 &&
    conversations.every((row) => activity.isMuted(row.channel.id))
  );
}

/**
 * Drop inactive and muted conversations from a built-in conversation section
 * and tell its status row how many it hid and whether to read on. A custom
 * section is the viewer's own pick, and hiding its members would walk its
 * whole membership by ID looking for rows to show, so it lists them all.
 */
function hideInactiveConversations(
  section: ChannelSectionKey | undefined,
  entries: readonly ChannelRailRow[],
  rows: ChannelRailRow[],
  options: SectionOptions
): ChannelRailRow[] {
  const sectionActivity = options.activity;
  if (
    !sectionActivity ||
    (section !== 'direct_messages' &&
      section !== 'team_channels' &&
      section !== 'channels') ||
    options.preferences[section]?.hideInactive === false
  ) {
    return rows;
  }

  // Judge the section by every loaded member, not the rows a display filter
  // such as Unread only left.
  const activity = mutedAsWhole(entries, sectionActivity)
    ? { ...sectionActivity, isMuted: () => false }
    : sectionActivity;
  const kept = rows.filter(
    (row) =>
      row.kind !== 'conversation' ||
      showsInFocusedSection(row.channel, activity)
  );
  const hidden = rows.length - kept.length;

  return kept.map((row) =>
    row.kind === 'status'
      ? {
          ...row,
          inactive: {
            hidden,
            more: inactivePaging(row.group, activity, options),
          },
        }
      : row
  );
}

/** Filter after assigning membership so hidden channels never leak into another section. */
function applySectionPreferences(
  rows: ChannelRailRow[],
  options: SectionOptions,
  expandedGroups: Record<ChannelsRailSection, boolean>
): ChannelRailRow[] {
  const result: ChannelRailRow[] = [];
  let section: ChannelSectionKey | undefined;
  let entries: ChannelRailRow[] = [];

  const channel = (row: ChannelRailRow) => {
    if (row.kind === 'conversation') {
      return row.channel;
    }

    if (row.kind === 'favorite') {
      return options.channelById(row.favorite.entityId);
    }

    return undefined;
  };

  const flush = () => {
    const preference = section ? options.preferences[section] : undefined;
    let open = true;
    if (section?.startsWith('label:')) {
      open = options.isLabelOpen?.(section.slice('label:'.length)) ?? true;
    } else if (
      section === 'favorites' ||
      section === 'direct_messages' ||
      section === 'team_channels' ||
      section === 'channels'
    ) {
      open = expandedGroups[section];
    }
    const defaultSort = section === 'favorites' ? 'manual' : undefined;
    const sort = preference?.sort ?? defaultSort;
    const filtered = entries.filter((row) => {
      if (row.kind !== 'conversation' && row.kind !== 'favorite') {
        return open;
      }

      if (!open && preference?.unreadWhenCollapsed === false) return false;
      if (!open && !options.unreadChannelIds.has(channel(row)?.id ?? '')) {
        return false;
      }
      return (
        !preference?.unreadOnly ||
        options.unreadChannelIds.has(channel(row)?.id ?? '')
      );
    });
    const visible = hideInactiveConversations(
      section,
      entries,
      filtered,
      options
    );

    if (sort && sort !== 'manual') {
      const channels = visible.flatMap((row) => channel(row) ?? []);
      const ordered =
        sort === 'name'
          ? channels.sort(compareChannelName)
          : sortChannels(channels, sort);
      const positions = new Map(ordered.map((item, index) => [item.id, index]));

      visible.sort(
        (left, right) =>
          (positions.get(channel(left)?.id ?? '') ?? positions.size) -
          (positions.get(channel(right)?.id ?? '') ?? positions.size)
      );
    }

    result.push(...visible);
    entries = [];
  };

  for (const row of rows) {
    if (row.kind === 'section' || row.kind === 'label') {
      flush();
      section = row.kind === 'label' ? `label:${row.label.id}` : row.group;
      result.push(row);
    } else {
      entries.push(row);
    }
  }

  flush();

  let directMessageIndex = 0;

  result.forEach((row, index) => {
    if (row.kind === 'label') {
      row.localIndex = index;
    }

    if (row.kind === 'conversation') {
      row.localIndex =
        row.group === 'direct_messages' ? directMessageIndex++ : index;
    }
  });

  return result;
}

/**
 * Keyboard-navigable rows in visual order. Collapsed sections contribute
 * only their heading; restored list modes keep their flat row ordering.
 */
export function buildChannelRailRows(
  tab: ChannelsTab,
  expandedGroups: Record<ChannelsRailSection, boolean>,
  items: ChannelRailItemsByScope,
  channelSectionRows: readonly ChannelSectionRow[],
  sectionOptions?: SectionOptions
): ChannelRailRow[] {
  if (tab === 'threads') {
    return [
      { kind: 'all-threads', id: ALL_THREADS_ROW_ID },
      ...items.threads.map(
        (channel, localIndex): ChannelRailRow => ({
          kind: 'conversation',
          id: rowKeyForChannel(channel.id),
          scope: 'threads',
          localIndex,
          channel,
        })
      ),
    ];
  }

  if (tab === 'recents') {
    return items.recents.map((channel, localIndex) => ({
      kind: 'conversation',
      id: `channel:${channel.id}`,
      scope: 'recents',
      localIndex,
      channel,
    }));
  }

  const rows: ChannelRailRow[] = [];

  const appendReferenceStatus = (
    section: ChannelSectionKey,
    group: 'favorites' | 'team_channels'
  ) => {
    const state = sectionOptions?.referenceStatuses?.[section];

    if (state) {
      rows.push({
        kind: 'reference-status',
        id: `reference-status:${section}`,
        section,
        group,
        state,
      });
    }
  };

  rows.push({
    kind: 'section',
    id: 'section:favorites',
    group: 'favorites',
  });
  rows.push(
    ...items.favorites.map(
      (favorite): ChannelRailRow => ({
        kind: 'favorite',
        id: rowKeyForFavorite(favorite),
        group: 'favorites',
        favorite,
      })
    )
  );
  appendReferenceStatus('favorites', 'favorites');

  rows.push({
    kind: 'section',
    id: 'section:direct_messages',
    group: 'direct_messages',
  });
  rows.push(
    ...items.direct_messages.map(
      (channel, localIndex): ChannelRailRow => ({
        kind: 'conversation',
        id: rowKeyForChannel(channel.id),
        group: 'direct_messages',
        scope: 'direct_messages',
        localIndex,
        channel,
      })
    )
  );
  rows.push({
    kind: 'status',
    id: 'status:direct_messages',
    group: 'direct_messages',
  });

  for (const group of ['team_channels', 'channels'] as const) {
    const channels = items[group];

    if (group === 'channels' && channels.length === 0) {
      continue;
    }

    rows.push({ kind: 'section', id: `section:${group}`, group });

    for (const channel of channels) {
      rows.push({
        kind: 'conversation',
        id: rowKeyForChannel(channel.id),
        group,
        scope: group,
        localIndex: 0,
        channel,
      });
    }

    rows.push({ kind: 'status', id: `status:${group}`, group });
  }

  let previousLabelId: string | undefined;

  for (const row of channelSectionRows) {
    if (row.kind === 'label') {
      if (previousLabelId) {
        appendReferenceStatus(`label:${previousLabelId}`, 'team_channels');
      }

      previousLabelId = row.label.id;
      rows.push({
        kind: 'label',
        id: rowKeyForLabel(row.label.id),
        group: 'team_channels',
        localIndex: 0,
        label: row.label,
      });
    } else if (row.labelId) {
      rows.push({
        kind: 'conversation',
        id: rowKeyForChannel(row.channel.id, row.labelId),
        group: 'team_channels',
        scope: 'team_channels',
        localIndex: 0,
        channel: row.channel,
        labelId: row.labelId,
      });
    }
  }

  if (previousLabelId) {
    appendReferenceStatus(`label:${previousLabelId}`, 'team_channels');
  }

  const ordered = orderChannelRailSections(rows, sectionOptions?.order ?? []);

  // Retain visual-order indexes for callers using the flat keyboard list.
  ordered.forEach((row, index) => {
    if (
      (row.kind === 'conversation' && row.group !== 'direct_messages') ||
      row.kind === 'label'
    ) {
      row.localIndex = index;
    }
  });

  if (sectionOptions) {
    return applySectionPreferences(ordered, sectionOptions, expandedGroups);
  }

  return ordered.filter(
    (row) =>
      row.kind === 'section' ||
      row.kind === 'label' ||
      !row.group ||
      expandedGroups[row.group]
  );
}

export type ChannelRailSectionRows = {
  heading: Extract<ChannelRailRow, { kind: 'section' | 'label' }>;
  rows: ChannelRailRow[];
};

/** Keep section identities stable while their independently scrolling rows change. */
export function groupChannelRailSections(rows: readonly ChannelRailRow[]) {
  const sections = new Map<ChannelSectionKey, ChannelRailSectionRows>();
  let current: ChannelRailSectionRows | undefined;

  for (const row of rows) {
    if (row.kind === 'section' || row.kind === 'label') {
      current = { heading: row, rows: [] };
      sections.set(row.kind === 'label' ? row.id : row.group, current);
    } else {
      current?.rows.push(row);
    }
  }

  return sections;
}

/** Keep saved sections in order and append new sections before All channels. */
export function orderChannelRailSections(
  rows: readonly ChannelRailRow[],
  order: readonly ChannelSectionKey[]
): ChannelRailRow[] {
  const sections = groupChannelRailSections(rows);
  const keys = [...new Set(order)].filter((key) => sections.has(key));
  const missing = [...sections.keys()].filter(
    (key) => key !== 'channels' && !keys.includes(key)
  );
  const insertion = keys.at(-1) === 'channels' ? keys.length - 1 : keys.length;
  keys.splice(insertion, 0, ...missing);

  if (sections.has('channels') && !keys.includes('channels')) {
    keys.push('channels');
  }

  return keys.flatMap((key) => {
    const section = sections.get(key);
    return section ? [section.heading, ...section.rows] : [];
  });
}

/**
 * Page at the rendered section boundary, not a source tail hidden by a label,
 * and never past a section that stopped at inactive conversations.
 */
export function getChannelRailPaginationScope(
  row: ChannelRailRow,
  rows: readonly ChannelRailRow[],
  expanded: Readonly<Record<ChannelsRailSection, boolean>>
): ChannelsSourceScope | undefined {
  const scope = sectionBoundaryScope(row, rows, expanded);
  const status = rows.find(
    (item) => item.kind === 'status' && item.group === scope
  );
  if (status?.kind === 'status' && status.inactive?.more !== undefined) {
    return status.inactive.more === 'auto' ? scope : undefined;
  }

  return scope;
}

function sectionBoundaryScope(
  row: ChannelRailRow,
  rows: readonly ChannelRailRow[],
  expanded: Readonly<Record<ChannelsRailSection, boolean>>
): ChannelsSourceScope | undefined {
  if (row.kind === 'section') {
    if (row.group === 'favorites' || !expanded[row.group]) {
      return;
    }

    const hasVisibleChannels = rows.some(
      (item) =>
        item.kind === 'conversation' &&
        !item.labelId &&
        item.scope === row.group
    );

    return hasVisibleChannels ? undefined : row.group;
  }

  if (row.kind !== 'conversation' || row.labelId) {
    return;
  }

  const last = rows.findLast(
    (item) =>
      item.kind === 'conversation' && !item.labelId && item.scope === row.scope
  );

  return last?.id === row.id ? row.scope : undefined;
}
