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

## Feed of cards

Behind `enable-notifications-feed` (`use-notifications-feed-flag.ts`, desktop
only), desktop Display options offer a Layout, List or Feed
(`InboxDisplayMenu`'s `layout`), kept per person in `layoutStorage` beside
Condensed (`createLayoutPreference`, `primitives/inbox-display.ts`), List by
default. With Feed, `views/notifications-feed.tsx` is the whole desktop view:
one centered column of cards under a `ListHeader` (title, All/Unread, filter,
clear, Display options without Condensed), with no list and no preview pane,
at every width. `NotificationsView` gets the feed's host as its `feed` prop
(`context/notifications-feed-host.ts`) only while the rollout is on; without
it, with List chosen, or on touch, the list and its preview are unchanged.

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
  virtualizer: a card far from view is not mounted, so neither is what it
  embeds. Never mount every card, and keep `keepMounted` to the shown row's
  card, the one the keys are on and the one holding the keyboard.
- A row is a card (`components/feed-card.tsx`) and, outside the card on its
  right, a rail (`components/feed-rail.tsx`): Mark done, Open (Shift: a new
  split) and More (`components/feed-row-menu.tsx`: Copy Link, Open in new
  split, the shared mute menu, and Mark Unread where the host offers it). The
  card has no X and no row of buttons; its footer holds only the row's own
  answers (`rowButtons` without Open) and is absent without any. In a pane
  84rem or wider the rail hangs outside the column, which the card then fills;
  narrower, it takes the column's right edge.
- `feedCardBody` (`primitives/feed-card.ts`) decides what a card is made of,
  and every piece is the app's own component, reached through the host. Never
  hand-build a look-alike, and never import the user context, a service client
  or block state in a view or component: add a capability to the host and
  build it in `notifications-inbox.tsx` or an entry file beside
  `inbox-reply-composer.tsx`. A card never opens another view inside it: what
  it shows is the entity itself.
  - A conversation (`feedConversation`: a direct message, a channel's
    messages, a thread, a mention): one `host.MessageThread`
    (`inbox-message-thread.tsx`: the channel's `EditableThread`) per top-level
    message its notifications name, oldest first, a notification inside a
    thread standing for its thread; then `host.ReplyComposer` with no thread
    id, for a new message to the channel. A thread is answered in its own
    reply input. A message sent from the card joins the card's messages by its
    id until the feed closes. A thread a notification is a reply inside
    (`repliedRootIds`, and a thread row's thread) mounts `expanded`: folded, a
    thread shows its oldest replies and would hide the one the row is about.
    The messages scroll inside the card past `min(48rem, 80vh)`, resting at
    their end (a reversed column), where the newest is.
  - A thread draws once: a message-sized skeleton stands until its first
    message and, when it has replies, all of them are read. Drawn earlier, the
    card showed the notification's text, then nothing while the thread
    suspended on its replies, then the whole thread. Each
    `host.MessageThread` takes `fallback`, the text of the row's notifications
    for that message (`feedThreadRoot`), shown only when the message can't be
    (deleted, out of reach, a failed read): a thread without its first message
    renders nothing, and a card must not be blank.
  - An email: `host.EmailThread` (`inbox-email-thread.tsx`: the app's
    `EmailThread` over the thread's own query, as the email block composes it,
    with `hideSubject`), in a frame as tall as its messages up to
    `min(48rem, 80vh)`, where the thread view scrolls by itself.
  - Comments on a Markdown document (`feedCommentThreads`): one
    `host.CommentThread` (`inbox-comment-thread.tsx`: `MessageThreadById`, the
    thread the document's margin shows, with its reply input open) per comment
    thread, oldest first. Showing the row mounts nothing more. A row with a
    comment numbered before comments were messages keeps its text lines: no
    message thread is read by a number.
  - A GitHub pull request: its notifications, then `host.PullRequest`
    (`inbox-pull-request.tsx`: the PR page's `PrMetadata`, and once Expand is
    pressed its `PrDescription` and `PrTimeline`, in the card). Expanding is
    work in the card.
  - An agent session: `host.AgentSession` (`inbox-agent-session.tsx`: the
    session's `Transcript` in a `min(48rem, 70vh)` frame, a virtual list that
    needs a height, and its `AgentComposer`).
  - A Markdown document or task: its notifications, then `host.Document`
    (`inbox-document.tsx`): a task's `TaskPropertiesPreview`, and a picture of
    the body, its Markdown from `useDocumentMarkdownQuery` drawn `inert` and
    clipped at 20rem with Show more. Showing the row makes the card `live`:
    the document's editor (`MarkdownDocument` over `loadMarkdownDocument`, no
    header) replaces the picture in a frame as tall as the picture was.
  - Any other row: its notifications as text (`FeedMessage`).
- A card never reads anything by mounting or by being in view, whatever it
  embeds, and never tells anyone the reader opened something. `preview()`
  marks a row seen when it is shown, in the feed as in the pane; the rail's
  done and open mark it too; add no read to a card or its observer. Each embed
  holds its component's own effects until the card is `opened`: the row is
  shown, or the reader works in the card. `opened` is a latch per mounted
  card (`FeedRowCard`): choosing another card must not take a mail's images
  away again, so it turns false only by the card unmounting.
  - The standalone channel thread reads nothing.
  - The email thread's load gate takes `holdRead`, and the thread view
    `holdOpenSignals` (`email-thread/primitives/open-signals.ts`): held, no
    message loads Macro's read-receipt pixel or a remote image, which would
    tell its sender the mail was opened; released, the bodies prepare again
    with both. The thread also sits under `MessageReadVisibilityProvider`
    with `held`, which its message list, with its own scroll root, keeps: mail
    that arrives under the card is unread too.
  - The comment thread sits under `MessageReadVisibilityProvider` with `held`.
  - The PR card mounts no `NotificationReadMarker`; a document's picture reads
    the body through `GET /documents/{id}/markdown`, which records nothing.
  A new embed needs the same: find everything its component does when
  mounted or visible that marks something read or reaches another person,
  and hold it or don't embed it.
- A card never shows the reader as having its channel, document or session
  open either. Tracking an entity at the connection gateway
  (`useEntitySubscription`) lists the reader among its live viewers and counts
  as an open among their recents, so every embed sits under
  `UntrackedEntitiesProvider` (`@service-connection/untracked`), which turns
  that tracking off for everything below it while its accessor reads true; an
  agent session loaded there also stays out of the sessions the reader viewed
  (`retainRecentlyViewed`). An untracked message thread gets no live updates:
  it reads only itself again as it mounts and when its row's `revision`
  changes (`refreshMessageThread`). An agent session is untracked until its
  card is `opened`, then followed live; until then its row's news reads it
  again. A document's picture reads its body again on news too.
- Only a Markdown document's row claims a block when shown: its card's editor
  is the document, which a tab mounts once, so the view's preview guard
  claims it as the pane's preview would (`blockTarget()`), and a document
  open elsewhere is activated there instead. Every other row is shown by its
  card alone (`feedShownByCard`): `blockTarget()` drops its block, the guard
  claims nothing, and `PreviewPanel` is never mounted in the feed. A calendar
  event has no block and no pane here: `preview()` skips the Calendar, the
  feed's layout has no outlet for the view's calendar route, and the rail's
  Open goes to the Calendar.
- The reader at work in a card shows its row: a press on a control of what a
  card embeds, or the keyboard entering it, selects the row as a press on the
  card does (`work`). A row already shown and still unseen (it has news since,
  or it was shown without being read) reports `onAct` instead, which marks it
  seen, once per revision.
- The channel input takes the keyboard through the feed's `focusReply`, two
  frames after it is asked: the virtualizer keeps a new card hidden until
  measured, and a hidden editor ignores focus.
- Esc in the channel input hands the keyboard back itself (`onEscape`). An
  embedded thread closes its own input on Esc and the keyboard goes with it:
  the feed's document-level check returns a keyboard left on `body` to the
  feed (`returnLostKeyboard`).
- What a mounted card fetches is its components' own reads, through their own
  query hooks and keys, so the caches are shared with the views they come
  from; nothing is fetched for an unmounted card, and nothing polls. Per
  mounted card: a conversation reads each top-level message by id
  (`useMessageTimelineByIdsQuery`) and its thread's replies when it has any
  (`useThreadRepliesQuery`), and its channel input reads the channel's
  participants and bots as in the channel; an email reads its thread
  (`useThreadQuery`) and, for the owner, its pending mailbox operations; a
  comment reads its thread (`useMessageThreadQuery`), the reader's access to
  the document (`useDocumentAccessLevelQuery`) and the document's unseen
  notifications; a PR reads its Soup record and, open, its mergeability
  (`usePrDetail`); an agent session acquires the shared `AgentSession` (its
  record, its log and the fold worker; released five seconds after the card
  unmounts); a document reads its body (`useDocumentMarkdownQuery`) and a
  task its properties. Only the shown document's card loads an editor.
- The embeds' modules load with the first card that shows them (`lazyNamed`
  in `notifications-inbox.tsx`), and each card's body is its own `Suspense`
  boundary, so one card waiting never detaches the feed.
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
all/none, one/two selected kinds, Only/All, reset, Unread, and legacy storage conversion.
For the feed, run
`bunx playwright test --config src/features/notifications-inbox/browser-test/playwright.config.ts feed.browser.e2e.ts`
(the fixture's `?feed` page, `?feed=list` for the rollout on with List
chosen, `&dark` for the dark theme; `NOTIFICATIONS_FEED_SCREENSHOT_DIR` saves
its screenshots) and the guide's feed checks. That page's cards embed the real
components over `browser-test/feed-fixture.tsx`'s data, except a PR's and an
agent session's, which stand in for reads the page can't answer: the page
answers their reads from `window.__fixtureResponses` and records what they try
to write (`__fixtureWrites`, `__notificationsRead` for a message's own read,
and `__tracked` for an entity told to the gateway as open), and the suite
watches the image requests that would tell a mail's sender it was opened. The
scroll test asserts all of them stay empty. Give a new embed's effects a
recorder there.
