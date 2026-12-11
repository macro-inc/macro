import type { DirectMessageGroup } from './core/teammate-dms';

export type ChannelsTab = 'browse' | 'recents' | 'threads';

/** The All tab's conversation lists, each its own paginated query. */
export type ChannelsGroup = 'team_channels' | 'channels' | 'direct_messages';

export type ChannelListSort = 'viewed_at' | 'updated_at' | 'created_at';

/** Lists with their own sort preference: the All tab groups and the Threads rail. */
export type ChannelsSortGroup = ChannelsGroup | 'threads';

/** Collapsible sections of the All tab. */
export type ChannelsRailSection = 'favorites' | ChannelsGroup;

/** A group inside the Direct messages section, with preferences of its own. */
export type DirectMessageGroupKey = `direct_messages:${DirectMessageGroup}`;

export type ChannelSectionKey =
  | ChannelsRailSection
  | `label:${string}`
  | DirectMessageGroupKey;
export type ChannelSectionPreferences = {
  sort?: ChannelListSort | 'name' | 'manual';
  unreadOnly?: boolean;
  /** Keep unread conversations visible below a collapsed heading; on by default. */
  unreadWhenCollapsed?: boolean;
  /** Preferred expanded body height in pixels; absent means size to content. */
  height?: number;
};

export type ChannelsQueryScope = ChannelsGroup | 'recents';

export type ChannelsViewState = {
  tab: ChannelsTab;
  expandedGroups: Record<ChannelsRailSection, boolean>;
  /**
   * Channel labels this user has collapsed. Labels themselves are team data;
   * only the open/closed state is personal, so it is stored by label id.
   */
  collapsedLabels: string[];
  /** The Direct messages groups this user has collapsed; both start open. */
  collapsedDirectMessageGroups: DirectMessageGroup[];
  /**
   * Threads tab filter: the conversation whose threads are shown, or all.
   * Kept in view state rather than the URL: a search-param change replaces the
   * split's history entry, which is too costly for a per-click filter.
   */
  threadsChannelId: string | undefined;
  sortBy: Record<ChannelsSortGroup, ChannelListSort>;
  sectionPreferences: Partial<
    Record<ChannelSectionKey, ChannelSectionPreferences>
  >;
  /** Personal display order, independent of shared section membership. */
  sectionOrder: ChannelSectionKey[];
};

export type ChannelsViewStateOptions = Partial<
  Omit<ChannelsViewState, 'expandedGroups' | 'sortBy'>
> & {
  expandedGroups?: Partial<ChannelsViewState['expandedGroups']>;
  sortBy?: Partial<ChannelsViewState['sortBy']>;
};
