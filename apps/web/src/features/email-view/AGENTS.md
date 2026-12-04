# Email view

Mail's list view: desktop sidebar and header, mobile pills and filter drawer,
the Soup-backed thread list, mail search, and `kind: "email"` saved views.

## Start here

- `email-view-context.tsx`: view state, navigation, and saved-view selection.
- `queries/email-query.ts` + `use-email-query.ts`: Soup filters, list reads,
  read admission, and local draft merge.
- `queries/email-search.ts` + `search/`: requests, `in:` scoping, and typed
  operators (`email-search-operators.ts`, kept in sync with the search
  service's `typed_operators.json`).
- `filters/email-saved-view.ts` + `filters/use-email-filters.tsx`: saved-view
  codec and the shared desktop/mobile filter model.

## Gotchas

- Write filters through `setFilters`/`clearFilters`, never by emptying facets.
  Never query while a selected view is loading or unavailable: that lists all
  mail under the view's name. Persist `beforeSavedView`, not the view's filters.
- Search spans every tab but Spam and Trash, narrowed only by `in:`
  (`searchScope`), never `tab`; read `shownTab`, not `state.tab`. A token
  typed in quotes from its start (`"is:unread"`) is text, never an operator
  (`readToken`), as the service reads it.
- Label reads can return an empty page with a cursor: `emptyListPages` advances
  up to 50 pages while showing loading, never the empty state. Gate loading UI
  on both `isLoading` and `showsPreviousRows`.
- Mounted lists refetch their first page after missed Soup updates
  (`revalidateMailListsAfterMissedUpdates`).
- Never treat a server page's row as cached (`shownRecord`): Undo shows a thread
  at once only if `restorePoint.listed` has it and it is predicted back.
- Build participant and subject ORs as balanced trees: flat ORs exceed the
  ingress depth limit.
- Defer `setFocused(false)` and `registerSearchField` cleanup to a microtask so
  unmounting Mail doesn't re-run disposing computations. Save reading-pane
  drags via `onWidthChangeEnd` so resizes don't snap back.
- Pass `photo_url` to `InboxAvatar`: inbox addresses often lack Macro profiles.
  Unread dots use presence in a tiny first unread page, never counts.
- `Cmd+F` yields to browser find while a thread or compose replaces the list
  header; `/` stays global Search. With `find-in-view-lists` on, `EmailList`
  takes `Cmd+F` (on the same tabs) for its list find over the loaded threads,
  and the header's field moves to `Cmd+Shift+F`.

## Checks

From `apps/web`:

- `bun run test src/features/email-view src/features/saved-views`
- `bunx playwright test --config src/features/email-view/browser-test/playwright.config.ts`

Docs: `docs/agent-guide/email.md`, `docs/design/saved-views.md`.
