import { arrayEquals, deepEqual } from '@core/util/compareUtils';
import type { ChannelEntity } from '@entity';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { canLabelChannel } from '../../../core/channel-label-eligibility';
import { sortChannels } from '../../../core/channel-sort';
import {
  DIRECT_MESSAGE_GROUPS,
  type DirectMessageGroup,
} from '../../../core/teammate-dms';
import type { ChannelsSourceScope } from '../../../queries';
import type {
  ChannelSectionKey,
  ChannelSectionPreferences,
  ChannelsQueryScope,
  ChannelsRailSection,
  ChannelsTab,
} from '../../../types';
import {
  ALL_THREADS_ROW_ID,
  type ChannelRailRow,
  type ChannelReferenceStatus,
  type ChannelSectionRow,
  rowKeyForChannel,
  rowKeyForDirectMessageGroup,
  rowKeyForFavorite,
  rowKeyForLabel,
} from '../ChannelsRailContext';

export type ChannelRailItemsByScope = Record<
  ChannelsQueryScope | 'threads',
  readonly ChannelEntity[]
> & {
  favorites: readonly Favorite[];
};

// One collator for every comparison: `localeCompare` with options builds a
// new one per call, which dominated sorting large sections.
const nameCollator = new Intl.Collator(undefined, { sensitivity: 'base' });

const compareChannelName = (left: ChannelEntity, right: ChannelEntity) =>
  nameCollator.compare(left.name, right.name) ||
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
  /**
   * The Direct messages group each DM is listed in (undefined: in neither).
   * Absent, Direct messages is one list, as for a viewer on no team.
   */
  directMessageGroupOf?: (
    channel: ChannelEntity
  ) => DirectMessageGroup | undefined;
  isDirectMessageGroupOpen?: (group: DirectMessageGroup) => boolean;
  /** Referenced-channel feedback; include custom sections only while expanded. */
  referenceStatuses?: Partial<
    Record<ChannelSectionKey, ChannelReferenceStatus>
  >;
};

/** Filter after assigning membership so hidden channels never leak into another section. */
function applySectionPreferences(
  rows: ChannelRailRow[],
  options: SectionOptions,
  expandedGroups: Record<ChannelsRailSection, boolean>
): ChannelRailRow[] {
  const result: ChannelRailRow[] = [];
  let section: ChannelSectionKey | undefined;
  // The Direct messages group the next rows belong to, when grouped.
  let directMessageGroup: DirectMessageGroup | undefined;
  // The group's heading, placed once its rows are filtered.
  let groupHeading: ChannelRailRow | undefined;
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

  const isConversation = (row: ChannelRailRow) =>
    row.kind === 'conversation' || row.kind === 'favorite';

  const isUnread = (row: ChannelRailRow) =>
    options.unreadChannelIds.has(channel(row)?.id ?? '');

  const isSectionOpen = () => {
    if (section?.startsWith('label:')) {
      return options.isLabelOpen?.(section.slice('label:'.length)) ?? true;
    }

    if (
      section === 'favorites' ||
      section === 'direct_messages' ||
      section === 'team_channels' ||
      section === 'channels'
    ) {
      return expandedGroups[section];
    }

    return true;
  };

  // A Direct messages group takes the section's choices for anything it
  // hasn't set itself. A collapsed section shows only its unread rows, unless
  // it hides them; inside an open section, a collapsed group does the same.
  const flush = () => {
    const open = isSectionOpen();
    const preference = section ? options.preferences[section] : undefined;
    const groupPreference = directMessageGroup
      ? options.preferences[`direct_messages:${directMessageGroup}`]
      : undefined;
    const groupOpen =
      !directMessageGroup ||
      (options.isDirectMessageGroupOpen?.(directMessageGroup) ?? true);
    const unreadOnly = groupPreference?.unreadOnly ?? preference?.unreadOnly;
    const unreadWhenCollapsed = open
      ? (groupPreference?.unreadWhenCollapsed ??
        preference?.unreadWhenCollapsed)
      : preference?.unreadWhenCollapsed;
    const defaultSort = section === 'favorites' ? 'manual' : undefined;
    const sort = groupPreference?.sort ?? preference?.sort ?? defaultSort;
    const visible = entries.filter((row) => {
      if (row.kind !== 'conversation' && row.kind !== 'favorite') {
        return open;
      }

      if (!open || !groupOpen) {
        return unreadWhenCollapsed !== false && isUnread(row);
      }

      return !unreadOnly || isUnread(row);
    });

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

    // An open group that Unread only empties drops its heading too, so the
    // section can say it has nothing unread; a collapsed group keeps it to be
    // opened, and an empty Team keeps it for its hint.
    if (
      groupHeading &&
      !(
        groupOpen &&
        unreadOnly &&
        !visible.some(isConversation) &&
        entries.some(isConversation)
      )
    ) {
      result.push(groupHeading);
    }
    groupHeading = undefined;
    result.push(...visible);
    entries = [];
  };

  for (const row of rows) {
    if (row.kind === 'section' || row.kind === 'label') {
      flush();
      section = row.kind === 'label' ? `label:${row.label.id}` : row.group;
      directMessageGroup = undefined;
      result.push(row);
    } else if (row.kind === 'direct-message-group') {
      flush();
      directMessageGroup = row.directMessageGroup;
      // A group heading shows only inside an open section.
      if (isSectionOpen()) groupHeading = row;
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
  const directMessageGroupOf = sectionOptions?.directMessageGroupOf;
  const directMessageRow = (
    channel: ChannelEntity,
    localIndex: number,
    directMessageGroup?: DirectMessageGroup
  ): ChannelRailRow => ({
    kind: 'conversation',
    id: rowKeyForChannel(channel.id),
    group: 'direct_messages',
    scope: 'direct_messages',
    localIndex,
    channel,
    ...(directMessageGroup ? { directMessageGroup } : {}),
  });

  if (directMessageGroupOf) {
    // Team, then External. An External group with nothing in it is left out;
    // an empty Team keeps its heading, which says how to start a DM.
    for (const group of DIRECT_MESSAGE_GROUPS) {
      const channels = items.direct_messages.filter(
        (channel) => directMessageGroupOf(channel) === group
      );

      if (group === 'external' && channels.length === 0) continue;

      rows.push({
        kind: 'direct-message-group',
        id: rowKeyForDirectMessageGroup(group),
        group: 'direct_messages',
        directMessageGroup: group,
        empty: channels.length === 0,
      });
      rows.push(
        ...channels.map((channel, localIndex) =>
          directMessageRow(channel, localIndex, group)
        )
      );
    }
  } else {
    rows.push(
      ...items.direct_messages.map((channel, localIndex) =>
        directMessageRow(channel, localIndex)
      )
    );
  }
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

/** Group rows under their section headings, keyed by section, in row order. */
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

/**
 * Every rebuild makes new row objects. A row equal to the previous row with
 * its ID keeps that object, and a rebuild that changes no row returns the
 * previous list itself, so the list, its sections and the rows on screen
 * rerun only for the rows that changed.
 */
export function keepUnchangedRows(
  previous: readonly ChannelRailRow[],
  next: readonly ChannelRailRow[]
): readonly ChannelRailRow[] {
  const previousById = new Map(previous.map((row) => [row.id, row]));
  const rows = next.map((row) => {
    const kept = previousById.get(row.id);
    // Sources hold equal copies of a channel; compare rows by value.
    return kept && deepEqual(kept, row) ? kept : row;
  });

  return arrayEquals(rows, previous) ? previous : rows;
}

/**
 * Regrouping makes new section objects. A section with the same heading and
 * rows keeps the previous object, so a section whose rows did not change does
 * no work, and an unchanged grouping returns the previous map itself.
 */
export function keepUnchangedSections(
  previous: ReadonlyMap<ChannelSectionKey, ChannelRailSectionRows>,
  next: Map<ChannelSectionKey, ChannelRailSectionRows>
): ReadonlyMap<ChannelSectionKey, ChannelRailSectionRows> {
  for (const [key, section] of next) {
    const kept = previous.get(key);
    if (
      kept &&
      kept.heading === section.heading &&
      arrayEquals(kept.rows, section.rows)
    ) {
      next.set(key, kept);
    }
  }

  const unchanged =
    arrayEquals([...previous.keys()], [...next.keys()]) &&
    [...next].every(([key, section]) => previous.get(key) === section);
  return unchanged ? previous : next;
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

/** Page at the rendered section boundary, not a source tail hidden by a label. */
export function getChannelRailPaginationScope(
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
