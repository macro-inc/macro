# Email view

## What it is

Mail's list view: desktop sidebar and header, touch pills and filter drawer,
the Soup-backed thread list, and saved email views.

## Start here

- `email-view-context.tsx`: view state, tab and thread navigation, the
  `mail.savedView` URL id, and saved-view selection.
- `queries/email-query.ts`: each tab's or saved view's Soup `ef` filter.
- `queries/use-email-query.ts`: list, search, read admission, local drafts.
- `queries/email-search.ts`: the search service request for a search's scope
  (all mail, or the view an `in:` filter names) and the list's filters.
- `views/mobile/email-search.tsx`: the touch search page's field and Cancel
  (`EmailMobileSearchField`) and the rows under it
  (`EmailMobileSearchSuggestions`); the mobile layout in `email-view.tsx` opens
  it from the search pill, puts the field in place of the list pane's header
  row, and keeps the list mounted below it. That row holds Show sidebar and
  the shown view's name (`views/mobile/email-tabs.tsx`) on the left, the
  search pill and filter drawer on the right.
  `primitives/create-email-mobile-search.ts` owns whether the page is open, and
  ends its search whenever it closes. On touch the Inbox's Focus, Signal and
  Noise are a pill row at the top of the list that scrolls with it
  (`components/EmailInboxPills.tsx`, also above the loading, empty and failed
  states), and the sidebar sheet lists Inbox, as the desktop sidebar does.
- `components/EmailDetailView.tsx` and `components/EmailComposeRouteView.tsx`:
  entries for a thread and a new email inside Mail. They hold the state and
  switch between the desktop views (`views/email-detail.tsx`,
  `views/email-compose-route.tsx`) and the touch ones in `views/mobile/`,
  which host the thread's or composer's own mobile header in the pane's top
  bar through `SplitHeaderScope`.
- `primitives/email-row-style.ts`: the Minimalist/Classic row style chosen in
  Settings → Email, a per-device preference passed to each row as
  `ListEntity.rowStyle`; phones always get Minimalist.
  `components/EmailRowStylePreview.tsx` draws Settings' inert sample of it
  with the real row, restoring Mail's list tokens that the settings card
  overrides.
- `primitives/create-email-row-labels.ts`: the labels each row shows after its
  tags (`ListEntity.labels`), named from the viewer's label list once per list
  through `@queries/email/label-names`, which the open thread's pill and side
  panel share.
- `primitives/create-email-open-thread.ts`: the reading pane following the
  keyboard cursor, and the thread it shows as the list's open entity, so Mark
  Done or Remind me on another row keeps that thread, its row and any
  selection they leave out (Home's `home-open-row.ts` is the same for its
  preview). While a follow is due, actions move on from focus.
- `primitives/create-search-scroll-reset.ts`: a new search starts at the top
  once its own results replace the rows kept on screen.
- `search/`: the `in:<view>` filter (`email-search-scope.ts`: parsing, the
  operator runs the field draws and the views it names), the operators the
  search service reads (`email-search-operators.ts`: which typed terms are
  operators, which are still being typed and left out of the search, and what
  finishes one; its tests and the service's read
  `crates/search_service/src/api/search/email_operators/typed_operators.json`),
  recent searches (`recent-searches.ts`, per person in browser storage; a
  search is remembered on Enter, a picked recent search, a thread opened
  from it, or leaving the field with its own results on screen, `hasResults`)
  and
  the rows the search field lists: views (then labels) while `in:` is typed,
  people after `from:`/`to:`/`cc:`/`bcc:`, labels and tags after `label:`,
  otherwise the filter a plain word stands for (`attachment` gives
  `has:attachment`; `has:attachments` reads as it), the operators that finish
  the typed token and mail from
  or to the people a name typed at the end names (up to three words, matched
  whole, digits allowed, by `components/view-shell/trailing-name.ts`, which the
  Search field shares), then recent searches
  (`create-email-search-suggestions.ts`, drawn by
  `components/EmailSearchSuggestionList.tsx`, fed people and labels by
  `queries/use-email-search-values.ts`, which reads them only while the
  field has focus and such an operator, or a name whose last word has three
  characters or more and a letter, is typed), behind
  `enable-email-wide-search`. `components/EmailSearchTips.tsx` is the
  operator list the header's info button shows on hover and the touch field's
  Search tips sheet shows, linking to the docs' `#search-mail` section; the
  button and sheet are the shared `components/view-shell/search-tips.tsx`,
  which the Search view uses with its own list.
  Operators are drawn by the shared
  `components/view-shell/search-operator-text.tsx`, which keeps a quoted
  value in its token.
- `filters/email-saved-view.ts`: the `kind: "email"` definition codec: strict
  capture, permissive read with skipped-setting issues, materialization,
  canonical comparison, scope resolution, and each tab's own filters.
- `filters/use-email-filters.tsx`: the Filters model shared by the desktop menu
  and the mobile drawer; each group is a field read from and written into the
  list's filters, active once it differs from what Clear returns to.
  `filters/use-label-filter-group.tsx` is its Labels group (the labels people
  made, by whole name, each inbox's together, with the inbox's avatar when
  there are several), stored under the `labels` facet that
  `filters/email-label-facet.ts` turns into the `Label` condition.
- `components/EmailFilterFields.tsx`: the builder's People and Subject
  editors; the mobile drawer shares People.
- `primitives/create-email-saved-view-draft.ts`: confirmed baseline, dirty
  state, and revision-aware reconciliation.
- `views/email-labels-section.tsx`: the sidebar's Labels section, drawn by
  `components/EmailSidebarLabels.tsx` from `core/sidebar-labels.ts` (each
  inbox's tree, eight rows, then `N more`). A
  row calls `openLabel`, which opens All filtered to that label alone;
  `activeLabelIds` and `filterViewTitle` read the labels All is filtered to.
- `views/email-saved-views.tsx`: sidebar section, menus, the builder dialog,
  header actions, unavailable and skipped-setting states. Saved-view rows use
  the shell's sidebar layout to choose drag or, in the navigation sheet,
  Move up and Move down. The unnamed mail-folder group, Library, Labels, and
  Saved views use shared `ViewSidebar` ordering with per-account local preferences; Accounts
  is explicitly pinned above those sections.
- Saved-view creation uses the shared `create-saved-view-creation` lifecycle and route-owned `SavedViewDraftHost` leave protection.

## Gotchas

- Append each new or duplicated view as a selected draft after saved email views; retain builder name, sharing, and filters until Save or Discard, and confirm leaving dirty new drafts without prompting for saved-view edits.
- Keep saved-view appearance live in sidebar rows and breadcrumbs even with unsaved filters; expose owner-only Change icon in the shared menus behind `enableEntityAppearance`.
- Give every inbox avatar the link's `photo_url` (`components/InboxAvatar.tsx`
  here): an inbox's address often has no Macro profile picture, so the address
  alone shows initials where the account picker shows a photo.
- Keep tags in the desktop Filters menu and mobile filter drawer, not in the
  sidebar; filter changes stay on the current tab. Labels sit after Tags in
  both, except on Reminders, whose read has no label filter.
- A search narrows by a selected label's stored name (`include_labels`), as
  `label:` does: hits carry no labels to check on the client, and a same-named
  label in another of the viewer's inboxes matches too. It waits for the label
  list while labels are ticked; a label it cannot name matches nothing, as its
  id matches no row of the list.
- A saveable tab is a built-in view: it starts from its own restrictions
  (`emailTabFilterState`) as facets plus `state.conditions`, which the Filters
  menu edits like a view's. `emailTabRefinements` keeps the tab's own query
  while those restrictions stand; otherwise the list queries as a view. Write
  filters through `setFilters`/`clearFilters`, never by emptying facets.
- A saved view opens on All. Its Read status, Done, attachment, calendar, tag,
  label and inbox filters live in the normal state so the Filters menu, inbox picker,
  and read admission keep working; its other conditions live in
  `state.conditions`.
- Never query while a selected view is loading or unavailable: that lists all
  mail under the view's name.
- Keep inbox reconciliation off while a view is open; an inbox no longer
  linked matches nothing instead of widening to every inbox.
- `beforeSavedView` restores the prior tab and inboxes on leaving, and is what
  local and entry persistence save while a view is open; never persist view
  filters as the user's own.
- The view records its split entry itself (`createEntryRecorder` in
  `persistence.ts`): the entry it mounts in, each entry it moves to while
  mounted (a thread, another tab), and every change to what the entry keeps,
  search included. The view can mount again without leaving its entry (an
  older-build tab does when a newer build takes the local cache over), and
  must come back on its own state, not the user-level copy that every tab of
  the browser profile writes. Only a reload or a new tab starts from that
  copy.
- `in:trash` and `in:spam` name folders the search index never holds:
  `parseEmailSearch` reports them as `unsearched` and keeps them in the query,
  which the service reads as matching nothing, and `EmailEmptyState` says
  search doesn't reach the folder, with an action that opens its tab.
- A search reaches all mail from every tab but Spam and Trash; only an `in:`
  filter in its text narrows it, through `EmailDataSourceInput.searchScope`,
  never `tab`. The tab's own slice is dropped; the Filters menu, inbox picker,
  alias and an open saved view's conditions are kept. Focus, Scheduled and
  Reminders hand their rows to the search while it runs. `setTab` during a
  search narrows it to the tab's view instead of leaving it, except
  Scheduled, Reminders, Spam and Trash, which have no view in the search
  index and end the search, as any tab does while no words are typed; the
  sidebar and the header read `shownTab` (the view a search runs in;
  `search`, which selects nothing, without an `in:` or before the open field
  has words), never `state.tab`.
- The Focus, Signal and Noise tabs read `showsInboxTabs`: they never show
  while the search field is open, empty or not, on desktop or phone. The field
  on screen (the desktop header's, or the touch search page) tells the view
  through `registerSearchField`; `searchHasText` alone is whether it holds a
  query. Empty, the field leaves the open tab's rows on screen under Search.
  Picking a view before a word is typed closes the field.
- Text with no words (`in:`, `in:se`, `in:sent `, `is:un`) runs no search of its own:
  `parsedSearch` stays on the last search that had words, or empty (the open
  tab's list, under Search) when there was none. The list, the header, the
  sidebar and the empty state all read it. What works on
  the typed text (narrowing a search, suggestions) parses that instead.
- Search inside a view intersects search hits with the view's own GraphQL
  predicate, as aliases do; local working copies are left out.
- `buildEmailSoupInput` sends the Attachments kinds to the server for the Inbox and
  All mail tabs (Archived, Calendar, Favorites and Shared included) and saved
  views, so pages come back full. Sent, Drafts, Spam and Trash, whose pages the
  attachment flags are not indexed for, and the Focus, Reminders and CRM email
  lists only refine the rows they loaded with the facet's own predicate, which
  applies the same MIME prefixes as the flags. A list with that clause is server
  membership, so it refetches when a pushed thread carries attachments
  (`mail-list-revalidation.ts`).
- Mail pushed while Soup updates were off never reaches the cache. When they
  resume (the socket reconnects, or its subscriptions reattach on a socket
  that stayed open), every mounted list that shows mail (`emailView` in its
  GraphQL input: Mail's tabs, saved views, read-admission and draft batches, Home's
  Noise and touch Signal, a record's email, Drive folders and project blocks
  that list mail, the legacy Mail unread dot) reads its first page again once
  the server listens (`SUBSCRIBE_REGISTRATION_MS` plus a random spread of up
  to `MAIL_CATCH_UP_SPREAD_MS`, as a server restart ends every client's break
  at once; a hidden tab waits until it shows). Breaks that end together get
  one pass, a pass that did not read every list is tried once more, and the
  span is `email.lists.catch_up` (`revalidateMailListsAfterMissedUpdates`).
  A scrolled list reads again only the later pages that no longer start
  where the page before them now ends; with keyset cursors new mail moves
  them all, so it reads every loaded page then. A read the pass gave up on
  is taken over by the next pass's, which a request that never answers
  would otherwise hold up. A list mounted later reads the server as it mounts.
  Desktop Home's Signal is the work feed, which follows the reconnect on its
  own.
- Sender filter edits refresh mounted importance lists that read membership
  from the server. A locally maintained list can rely on the push when the
  reply confirms the publish fit under the cap and the same Soup subscription
  stayed connected during the edit. Legacy Mail profiles, capped replies and
  interrupted subscriptions still use the scoped refresh.
- Build participant and subject ORs as balanced trees; a flat OR exceeds the
  ingress depth limit.
- The data source keeps the previous rows while a search loads only when
  asked (`keepRowsWhileSearching`) and reports it as `showsPreviousRows`; they
  never cross a tab change, and `isLoading` stays false while they show, so
  gate "loading" UI on both.
- A list page can arrive without a row but with a cursor (a label read that
  walked old mail). `emptyListPages` reads on from the server's own rows
  (`rawEntities`, so a page the client's filters empty doesn't count) until a
  row shows or the list ends, at most 50 pages a load, and the list reads as
  loading meanwhile: never show the empty state for such a page.
- Unread dots are presence in a small first unread page per view, never a count.
- The search field also says it was left (`setFocused(false)`) as it
  unmounts, inside the teardown of the view leaving Mail. Reading the list's
  data source (`source`) there runs computations being disposed again,
  which fails the navigation: leaving reads it in a microtask, and a field
  without the focus has nothing to leave. Releases from a cleanup wait the
  same way (`registerSearchField`).
- Cmd+F is registered for the whole desktop view in
  `use-email-search-hotkeys.ts` and focuses the list header's field through
  `registerListSearch`; while a thread or a new email has replaced that
  header it stays unhandled, so the browser can find text in the thread or
  draft. Email binds no `/`; as in every other view, it opens the app
  sidebar's Search view.
- `ViewShell.Main` holds the list at the width `use-reading-pane-list-width.ts`
  reads beside the reading pane, so every drag must be saved through
  `onWidthChangeEnd`; an unsaved one snaps back on the next resize.

## Checks

Run from `apps/web`:

- `bun run test src/features/email-view src/features/saved-views`
- `bun run type-check`

## Related

- `docs/design/saved-views.md` and `docs/agent-guide/email.md` at the
  repository root.
