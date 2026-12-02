# Notifications inbox

The app entry `notifications-inbox.tsx` supplies the per-user storage and feed
adapters. `core/` owns row/category semantics, `primitives/` owns reactive state,
`components/` renders controls, and `views/` composes the inbox.

## Filters

- Store `selectedCategories`: no selection shows every kind, including future kinds; selected kinds form a union.
- Carry the empty-selection intent in `InboxScope.allKinds`; selecting every known category still sends an explicit type list.
- Keep All/Unread independent of the category selection and its badge count.
- Keep checkbox selection separate from effective visibility: `isSelected` drives filters, while `isShown` limits clear-by-kind actions.
- Convert legacy `hiddenCategories` on read using the existing per-user storage key, and write only the new shape.
- Reset clears selected categories without changing All/Unread; no hidden-all state exists.
- Keep desktop `InboxFilterMenu` and touch `InboxFilterDrawer` on the shared groups and filter primitive.

## Feed of cards

Behind `enable-notifications-feed` (`use-notifications-feed-flag.ts`, desktop
only), `views/notifications-feed.tsx` is the whole desktop view: one centered
column of cards under a `ListHeader` (title, All/Unread, filter, clear,
settings), with no list and no preview pane, at every width. `NotificationsView`
gets the feed's host as its `feed` prop (`context/notifications-feed-host.ts`);
without it, or on touch, nothing changes.

- The list is not mounted, but its controller is the feed's too: `listItems()`
  (stacks never unfold), `list.focus` and the list's hotkeys decide which card
  the keys are on (`focusedId`, passed as a memoized id: the focused item is a
  new object on every list change, and a new value would scroll the feed back
  to it). Don't give the feed a second selection or its own keys.
- The keyboard's home (`keyboardHome()`) is the frame around the feed, which
  stays mounted while the cards are away, where the list's grid is otherwise;
  `focusList` prefers the feed's scroller inside it. Both carry
  `data-pane-focus`, so the header's Tab and 1/2 answer from them.
- Loading, a failed load, no matches and an empty inbox are the list's own
  states (`listStates()`), shown in the feed's column.
- The feed renders the list's `rows()`, keyed by row id, in a `virtua`
  virtualizer: a card far from view is not mounted, so neither is its reply
  box. Never mount every card, and keep `keepMounted` to the shown row's card,
  the one the keys are on and the one holding the keyboard.
- A card never reads anything by mounting. `preview()` marks a row seen when
  it is shown, in the feed as in the pane; add no read to a card or its
  observer.
- A row of channel messages is shown by its card alone: `blockTarget()` drops
  its channel block, so the preview guard claims nothing for it and
  `PreviewPanel` is not mounted. Any other shown row embeds `previewPane()` in
  its card, claimed as in the pane; only one card embeds it. A calendar event
  has no block and no pane here: `preview()` skips the Calendar, the feed's
  layout has no outlet for the view's calendar route, and the card's Open goes
  to the Calendar.
- The reply box is the host's `ReplyComposer` (`inbox-reply-composer.tsx`: the
  channel input over the channel's, or the thread's, own draft keys).
  `feedReplyTarget` (`primitives/feed-card.ts`) decides channel or thread; views
  must not import the user context or the send mutation themselves.
- A reply box takes the keyboard through the feed's `focusReply`, two frames
  after it is asked: the virtualizer keeps a new card hidden until measured,
  and a hidden editor ignores focus.
- Cards add no data fetching: they show the row's own notifications, and the
  embedded preview is the view's one preview.
- The feed's scroller is focusable (`tabIndex={-1}`) so a press on a card
  keeps the keyboard inside the split, and choosing a card moves the list's
  focus to its row: the list's keys must act on the row the reader chose.
- Nothing scrolls while the loaded cards end above the fold, so the end is
  checked without a scroll too: by the feed as cards land or it grows taller
  (`onNearEnd`), and by the view's own check on every change of the inbox,
  against the feed's scroller.

## Clear

- A clear's undo, from its notice (`keepFocus` Undo) or Cmd+Z, gives the list the keyboard back as it starts, before the server answers, as a done's undo does, unless its split is no longer active or the keyboard has left the list's column (`returnToListOnUndo` in `views/notifications-view.tsx`).

## Checks

From `apps/web`, run `bun run test -- src/features/notifications-inbox`.
Run `just check` at the repository root and `bun run check` in `apps/web`.
Follow `docs/agent-guide/notifications.md` for signed-in desktop and touch checks:
empty selection, one/two selected kinds, reset, Unread, and legacy storage conversion.
For the feed, run
`bunx playwright test --config src/features/notifications-inbox/browser-test/playwright.config.ts feed.browser.e2e.ts`
(the fixture's `?feed` page; `NOTIFICATIONS_FEED_SCREENSHOT_DIR` saves its
screenshots) and the guide's feed checks.
