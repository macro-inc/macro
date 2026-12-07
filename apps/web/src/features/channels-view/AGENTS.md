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
- Give `rail/next/` section rows a scroll root only once `section-rows-scroll.ts`
  reads their start (the virtualizer holds their height): a guessed start mounts rows it drops.

## Checks

From `apps/web`:

- `bun run test src/features/channels-view src/lib/queries/channel src/lib/queries/soup/graphql/items.test.ts`
- `bunx playwright test --config src/features/channel/Channel/browser-test/playwright.config.ts`
- `bunx playwright test --config src/features/channels-view/<dir>/playwright.config.ts` for `browser-test` (rows under pending transitions) and `components/rail/next/browser-test` (under `tests/view-parity/isolated-network.sh ""` where the host network changes)

Docs: `docs/agent-guide/channels.md`,
[channels e2e guide](../../../tests/channels-e2e/AGENTS.md).
