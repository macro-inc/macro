# Notifications inbox

Inbox filter state, category clear/undo, and feed composition.
`notifications-inbox.tsx` supplies per-user storage and feed adapters.

## Gotchas

- Store `categories: 'all' | InboxCategory[]`: `'all'` includes future kinds;
  `[]` matches nothing and stops reads and hides cached rows. Carry Select all
  in `InboxScope.allKinds`, keep All/Unread independent, and convert legacy
  `selectedCategories`/`hiddenCategories` on read, writing only the new shape.
- Scope every clear to the selected kinds (`clearFor`) and label menus as
  filtered when a type filter is active. Undo (notice Undo or Cmd+Z) restores
  list focus at once (`returnToListOnUndo` in `views/notifications-view.tsx`)
  unless the split is inactive or focus left the list column.
- On touch, fold a done row (`SwipableRow` `collapseRow` via
  `setCollapseEntity`) before the feed hides it so the animation runs; row
  dividers live inside `SwipableRow` so folded rows leave no orphan lines.
- Mark preview `StaticMarkdown` `inert` so tapping a link opens the row.
  Strip `<m-reply-target>` quotes via `channelMessagePreview`
  (`withoutReplyQuotes` in `features/notifications/notification-metadata.ts`).
- Render changing sender/reactor avatars in a keyed `<Match>` (or reactive
  props), never a non-keyed `<Match>` child, or they go stale.
- Group chats show the chat name/picture with the sender in the body
  (`features/channel/group-chat-name.ts`), never the last sender as row author.

## Related

- `docs/agent-guide/notifications.md` ·
  `apps/web/src/features/channel-notification-stacks/AGENTS.md`
