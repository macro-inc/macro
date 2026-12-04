# Email view

## What it is

Mail's list view: desktop sidebar and header, mobile pills and filter drawer,
Soup-backed thread list, mail search, and `kind: "email"` saved views.

## Start here

- `email-view-context.tsx`: view state, tab/thread navigation, `mail.savedView`
  URL ID, and saved-view selection.
- `queries/email-query.ts` + `queries/use-email-query.ts`: tab/view Soup `ef`
  filters, list reads, read admission, and local draft merge.
- `queries/email-search.ts` + `search/`: search-service requests, `in:<view>`
  scoping (`email-search-scope.ts`), and typed operators
  (`email-search-operators.ts`, synced with
  `crates/search_service/src/api/search/email_operators/typed_operators.json`).
- `filters/email-saved-view.ts` + `filters/use-email-filters.tsx`: saved-view
  codec and shared desktop/mobile filter model.
- `views/email-saved-views.tsx` + `views/email-labels-section.tsx`: sidebar
  sections and saved-view creation (`create-saved-view-creation`).
- `components/EmailDetailView.tsx` + `components/EmailComposeRouteView.tsx`:
  desktop/mobile detail and compose route entries.
- `primitives/create-email-open-thread.ts` + `primitives/email-row-style.ts`:
  reading-pane cursor following and per-device Minimalist/Classic row style.

## Gotchas

- **Saved views & filters:** Write filters through `setFilters`/`clearFilters`,
  never by emptying facets. Never query while a selected view is loading or
  unavailable (that lists all mail under the view's name). Keep inbox
  reconciliation off while a view is open, and persist `beforeSavedView` rather
  than active view filters.
- **Search scoping:** Search spans all mail from every tab except Spam/Trash
  (narrowed only by `in:` via `searchScope`, never `tab`); `in:trash` and
  `in:spam` are unindexed (`unsearched`). Read `shownTab` in sidebar/header,
  not `state.tab`, and hide Focus/Signal/Noise tabs whenever the search field
  is open (`showsInboxTabs`). Text with no query words keeps `parsedSearch` on
  the previous search.
- **Empty cursor pages & loading:** Label reads can return an empty page with a
  cursor; `emptyListPages` advances up to 50 pages while showing loading —
  never show empty state on an intermediate empty page. Gate loading UI on both
  `isLoading` and `showsPreviousRows`.
- **Reconnect catch-up & sender filters:** Mounted `emailView` lists refetch
  their first page after missed Soup updates (`revalidateMailListsAfterMissedUpdates`,
  span `email.lists.catch_up`). Sender filter edits refresh server-membership
  importance lists when pushes overflow or subscriptions drop.
- **Ingress depth & attachments:** Build participant/subject ORs as balanced
  trees (flat ORs exceed ingress depth limit). Server attachment flags cover
  Inbox/All/saved views; Sent, Drafts, Spam, Trash, Focus, and Reminders refine
  client-side.
- **Teardown & split persistence:** Defer `setFocused(false)` / `registerSearchField`
  cleanup to a microtask so unmounting Mail does not re-run disposing
  computations. `createEntryRecorder` (`persistence.ts`) owns per-split state;
  save reading-pane drags via `onWidthChangeEnd` so resizes do not snap back.
- **Avatars & hotkeys:** Pass `photo_url` to `InboxAvatar` (inbox addresses
  often lack Macro profiles). Unread dots use presence in a tiny first unread
  page, never counts. `Cmd+F` yields to browser find while a thread/compose
  replaces the list header; `/` stays global Search.

## Checks

From `apps/web`:

- `bun run test src/features/email-view src/features/saved-views`
- `bunx vitest run src/lib/queries/email/draft-sync` (when touching draft sync)
- `bunx playwright test --config src/features/email-view/browser-test/playwright.config.ts`
- `bun run type-check`

## Related

- `docs/design/saved-views.md` · `docs/agent-guide/email.md` · `docs/architecture/email.md`
