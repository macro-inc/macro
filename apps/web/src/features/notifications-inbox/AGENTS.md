# Notifications inbox

## What it is

The Notifications inbox filter state, category clear/undo behavior, and feed
composition. `notifications-inbox.tsx` supplies per-user storage and feed
adapters; `core/`, `primitives/`, `components/`, and `views/` follow the
standard feature layering.

## Gotchas

- **Category storage contract:** Store `categories: 'all' | InboxCategory[]`
  (`'all'` includes future kinds; `[]` matches nothing and stops reads/hides
  cached rows). Carry Select all in `InboxScope.allKinds`, keep All/Unread
  independent, and convert legacy `selectedCategories`/`hiddenCategories` on
  read while writing only the new shape.
- **Filtered clears & undo focus:** Scope every clear to selected kinds
  (`clearFor`) and label menus as filtered when a type filter is active. Clear
  undo (notice `keepFocus` Undo or Cmd+Z) restores list keyboard focus
  immediately (`returnToListOnUndo` in `views/notifications-view.tsx`) unless
  the split is inactive or focus left the list column.
- **Hover never moves list focus:** `e`, Enter and the arrows act on
  `list.focus`, which only a click, a row menu or the keys set. Rows have no
  hover handler: one let a row crossed by the pointer, or slid under a resting
  pointer by an arriving notification, take a done meant for the clicked row
  (unlike Mail and Tasks, whose lists still focus on hover).
- **Swipe collapse & dividers:** On touch, fold a done row (`SwipableRow`
  `collapseRow` via `setCollapseEntity`) *before* the feed hides it so the
  animation runs; draw row dividers inside `SwipableRow` so folded rows do not
  leave orphan lines.
- **Inert previews & reply quotes:** Mark preview `StaticMarkdown` instances
  `inert` so tapping links opens the row instead of navigating away. Strip
  `<m-reply-target>` quotes via `channelMessagePreview` (`withoutReplyQuotes`
  in `features/notifications/notification-metadata.ts`).
- **Keyed sender avatars:** Render changing sender/reactor avatars inside a
  keyed `<Match>` (or reactive props), never a non-keyed `<Match>` child.
- **Group chats:** Show the chat name/picture with the sender in the body
  (`features/channel/group-chat-name.ts`), never the last sender as row author.

## Checks

From `apps/web`:

- `bun run test -- src/features/notifications-inbox`
- `bun run check` (and `just check` from repo root)

## Related

- `docs/agent-guide/notifications.md` ·
  `apps/web/src/features/channel-notification-stacks/AGENTS.md`
