# Chat view

Chat's desktop sidebar, mobile conversation lists, section membership, unread
projections, and routed conversation detail.

## Start here

- `queries.ts` + `channels-view.tsx`: bounded list sources, the shared local
  channel pool, and view composition.
- `components/rail/ChannelsRail.tsx` (legacy) and `components/rail/next/`
  (`enable-chat-sidebar-sections`): sections, favorites, on-screen windowing.
- `queries/channel-list-search-pool.ts`: adapts `useChannelDirectory` for seed,
  search, and mobile pins.
- `core/member-discovery.ts`: forward-cursor discovery of uncached section
  members (25 at a time, Load more after 100 misses).

## Gotchas

- Never pass a whole membership to `queries/channel/by-ids` (ast-grep
  `ts-/tsx-channel-by-id-reads-windowed`): look up only rows on screen in open
  sections through one `useChannelWindow`. Collapsed or off-screen sections
  fetch nothing and render directory records.
- A filling directory is partial: whole-membership actions (section mute,
  snooze, read, scope checks) await `directory.readComplete(signal)` or
  `directory.complete()`. Seed sections from it only until Soup answers.
- Recreate query graphs and reference batches on account-session changes
  (including same-viewer reauth), never on sort, cache, or tab changes. Treat
  missing reference IDs as unavailable only after a cached or fetched Soup page.
- Unread-only and collapsed sections filter by `unreadOrMentionedChannelIds`
  (the app-rail dot); row dots and section counts read `unreadChannelIds`.
  `useCollapsedUnreadChannels` pages past the newest 100 only while a section
  on screen lists them.
- Keep `/channel-labels` and `/channel-sections` in separate account-scoped
  caches and refetch membership after writes. Team channel deletes pass
  `channel.teamId`; rail and title menus keep `CHANNEL_ACTION_VIEW_CONTEXT`.
- Open Live rows via `openChannelCallTab` with the call ID for pre-join (omit
  it only when already joined).

## Rendering

- The sectioned sidebar (`components/rail/next/`) lists each section's rows in the rail's own scroll root, offset by where the section starts. `section-rows-scroll.ts` gives a section's rows no scroll root until that start is read, once the update that placed the section has finished (again for a reopened section, a new rail root, or rows the section scrolled itself), and `ChannelRailVirtualizer` holds the rows' height until it has a root; a section mounted at a guessed start creates a screenful of rows and drops all but its overscan a frame later, which slowed opening Chat on large accounts.

## Checks

From `apps/web`:

- `bun run test src/features/channels-view src/lib/queries/channel src/lib/queries/soup/graphql/items.test.ts`
- `bunx playwright test --config src/features/channel/Channel/browser-test/playwright.config.ts`
- `bunx playwright test --config src/features/channels-view/components/rail/next/browser-test/playwright.config.ts` (backend-free, under `tests/view-parity/isolated-network.sh ""` where interfaces change): opening the sectioned sidebar creates only the rows each section shows, and a section scrolled into view mounts exactly its rows in view and their overscan.

Docs: `docs/agent-guide/channels.md`,
[channels e2e guide](../../../tests/channels-e2e/AGENTS.md).
