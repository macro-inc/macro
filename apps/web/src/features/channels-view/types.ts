export type ChannelsTab = 'browse' | 'recents' | 'threads';

/** The All tab's conversation lists, each its own paginated query. */
export type ChannelsGroup = 'team_channels' | 'channels' | 'direct_messages';

/** A list's timestamp sort, newest first; stored per list in `sortBy`. */
export type ChannelListSort = 'viewed_at' | 'updated_at' | 'created_at';

/**
 * A conversation list's order: a timestamp sort, or A to Z by name. A
 * section's name sort lives in its section preferences, which every deployed
 * build parses, never in `sortBy`, which older builds reject whole.
 */
export type ChannelListOrder = ChannelListSort | 'name';

/** Lists with their own sort preference: the All tab groups and the Threads rail. */
export type ChannelsSortGroup = ChannelsGroup | 'threads';

/** Collapsible sections of the All tab. */
export type ChannelsRailSection = 'favorites' | ChannelsGroup;

export type ChannelSectionKey = ChannelsRailSection | `label:${string}`;
export type ChannelSectionPreferences = {
  sort?: ChannelListOrder | 'manual';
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
