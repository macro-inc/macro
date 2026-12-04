# Chat view

## What it is

Chat's desktop sidebar, mobile conversation lists, section membership, unread
projections, and routed conversation detail.

## Start here

- `queries.ts` + `channels-view.tsx`: bounded list sources, shared local
  channel pool, and view composition.
- `components/rail/ChannelsRail.tsx` (legacy) and `components/rail/next/`
  (`enable-chat-sidebar-sections` redesign): section membership, favorites, and
  on-screen reference windowing.
- `queries/channel-list-search-pool.ts`: adapts `useChannelDirectory`
  (`lib/queries/channel/directory.ts`) for initial seed, search, and mobile pins.
- `core/member-discovery.ts`: forward-cursor discovery for uncached section
  members (25 at a time, Load more after 100 misses).

## Gotchas

- **Windowed by-ID lookups (CI-enforced):** Never pass a whole membership to
  `queries/channel/by-ids` (`ts-/tsx-channel-by-id-reads-windowed`). Look up by
  ID only rows on screen in open sections (`reportSectionRange` /
  `onRowsOnScreen`) via one `useChannelWindow` (`lib/queries/channel/window.ts`,
  <= 200 IDs in <= 16 chunks of <= 25). Collapsed/off-screen sections fetch
  nothing and render directory records.
- **Directory completeness:** Whole-membership actions (section mute/snooze/read,
  scope checks) must await `directory.readComplete(signal)` or
  `directory.complete()`, because a filling directory is partial. Seed sections
  from the directory only until Soup answers (an empty Soup page replaces seed).
- **Account-session resets:** Recreate query graphs and reference batches on
  account-session changes (including same-viewer reauth), never on sort, cache,
  or tab changes. Require a cached or fetched Soup page before treating missing
  reference IDs as unavailable (an empty offline index proves nothing).
- **Unread projections & paging:** Filter Unread-only and collapsed sections by
  `unreadOrMentionedChannelIds` (matching the app-rail dot), while row dots and
  section counts read `unreadChannelIds`. `useCollapsedUnreadChannels` holds the
  100 newest unread channels and loads further pages only while a section on
  screen lists them (dropping later pages via `resetToInitialPage` once hidden;
  repairing shifted cursors via `graphqlRepairContinuations`).
- **Separate caches & channel delete:** Keep `/channel-labels` and
  `/channel-sections` in separate account-scoped caches (refetch authoritative
  membership after writes). Delete actions pass `channel.teamId` for team
  channels; keep `CHANNEL_ACTION_VIEW_CONTEXT` on rail/title menus.
- **Live rows & tracing:** Open Live rows via `openChannelCallTab` with the
  call ID for pre-join (omit only if already joined). Keep
  `channels.sidebar.*.render` and `.references` under the routed view flow.

## Checks

From `apps/web`:

- `bun run test src/features/channels-view src/lib/queries/channel src/lib/queries/soup/graphql/items.test.ts`
- `bunx playwright test --config src/features/channel/Channel/browser-test/playwright.config.ts`
- `bun run check`

## Related

- `docs/agent-guide/channels.md` · `apps/web/tests/channels-e2e/AGENTS.md`
