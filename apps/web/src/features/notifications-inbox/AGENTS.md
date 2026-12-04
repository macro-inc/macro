# Notifications inbox

The app entry `notifications-inbox.tsx` supplies the per-user storage and feed
adapters. `core/` owns row/category semantics, `primitives/` owns reactive state,
`components/` renders controls, and `views/` composes the inbox.

## Filters

- Store `categories: 'all' | InboxCategory[]`: all shows future kinds too; an empty array shows nothing, and explicit kinds form a union.
- Carry Select all in `InboxScope.allKinds`; explicit selections send a type list, and None stops reads and hides cached rows.
- Keep All/Unread independent of the category selection and its badge count.
- Scope every clear to the selected kinds (`clearFor`), and say so: while a type filter is on, the desktop `InboxClearMenu` and touch `InboxClearDrawer` name the kinds ("Filtered to Mentions and Email") and label Clear today and Clear all as filtered; Clear by kind lists only the selected kinds, and drops out when one kind is selected.
- Convert legacy `selectedCategories` (empty meant all) and `hiddenCategories` on read using the existing per-user storage key, and write only the new shape.
- Reset restores all kinds without changing All/Unread; the badge counts excluded kinds and Clear is disabled for None.
- Show Only on desktop hover or keyboard focus and always on touch; the isolated kind offers All, and Select all / None stay available above the choices.
- Keep desktop `InboxFilterMenu` and touch `InboxFilterDrawer` on the shared groups and filter primitive.

## Clear

- A clear's undo, from its notice (`keepFocus` Undo) or Cmd+Z, gives the list the keyboard back as it starts, before the server answers, as a done's undo does, unless its split is no longer active or the keyboard has left the list's column (`returnToListOnUndo` in `views/notifications-view.tsx`).

## Checks

From `apps/web`, run `bun run test -- src/features/notifications-inbox`.
Run `just check` at the repository root and `bun run check` in `apps/web`.
Follow `docs/agent-guide/notifications.md` for signed-in desktop and touch checks:
all/none, one/two selected kinds, Only/All, reset, Unread, and legacy storage conversion.
