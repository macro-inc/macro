# Query-backed list views

Status: design note for future iteration; this architecture is not yet fully
implemented.

## Goal

List views need one collection definition to drive both their mounted UI and
navigation after the list has opened an entity in the same split. The query and
pagination lifetime must follow the split panel, while rendering and expensive
reactive memoization should follow the mounted view.

## Layers

### Data source

A data source owns querying and fetching operations. Its values are exposed as
plain functions rather than source-owned memos so the caller decides where a
read is tracked.

The base contract should only contain data, request status, errors, and refresh.
Features extend that contract with their own operations. Pagination is not
required by every data source, so a paginated feature source adds `hasMore`,
`isLoadingMore`, and `loadMore` itself.

Tasks additionally exposes its per-group continuation sources. Each group
source returns raw group query data and its own pagination operations. The
source does not filter entities, sort them, or build list rows.

### List model

A feature-owned list model defines the semantic collection presented by the
view. It applies every rule that can change which entity navigation should open
next:

- tab and facet predicates
- sorting and grouping
- collapsed-group visibility
- parent and continuation-page merging
- deduplication
- selection of the pagination source for a row

The model exposes plain functions, including `items()` and a feature-specific
pagination resolver. The same model is used by rendering, the list controller,
and cross-block keyboard navigation.

### Controller and rendering

The data source, list model, controller, and cross-block navigation hotkeys are
owned by the split panel. They remain available after the list opens a block,
so j/k navigation can read the latest projected collection and fetch another
page when it reaches the end.

The mounted view creates local memos around the model functions for efficient
rendering and virtualization. Those memos belong beneath the view's Suspense
boundary. Presentation-only derivations remain local to row components.

The list controller must pull the model's current items during operations
instead of eagerly memoizing them in its panel-owned root. This lets mounted
rendering choose its reactive owner while off-screen navigation reads current
query and group pages on demand.

Row selection uses keyed subscriptions: changing one selected identity notifies
only its rows. Use `focus.isFocused(rowKey)` for row highlights so keyboard
navigation updates only the previous and next focused rows.

### Sticky group headers

`ListViewport.isSticky` opts structural rows into `StickyVirtualizer`, also used
by the next-soup task list. On desktop, `ListViewport` keeps the current header
and any focused row mounted, pins the real header with an opaque backing, and
pushes it away at the next group. Header selection uses measured offsets rather
than fixed row heights. `ListViewport` disables sticky group placement on touch;
focused rows stay mounted for navigation. The exposed scroll handle keeps desktop
keyboard targets below the destination header; `stickyInset` reserves persistent
chrome separately from `startMargin`. `ListViewport.start` scrolls above the rows
(a block's tutorial row) and becomes their `startMargin`, so list focus skips it.
For a one-page host, pass `scrollContainer`, the measured `scrollStart` before
rows, and `stickyInset` for its pinned heading. The list does not add a nested
scroller; paging and focused-row navigation use the host viewport.
With `touchInset`, a list that owns its scroller reserves bottom clearance after
the virtual rows equal to
`max(var(--safe-bottom), var(--mobile-content-inset-bottom)) + 16px` on touch.
An external scroller's host owns its bottom clearance.

### Boundary pagination

`useListInteractions` accepts `navigation.onBeforeMove` for paginated
collections. Returning `false` consumes the key without moving focus. A list
can use this at its final loaded row to start `loadMore`, keep repeated key
presses on that row while loading, and allow the next move once rows append.
When the source has no continuation, the guard should return `true` so normal
navigation can cross into the next group or section.

### Enter beside the list

Pass `element`, the list's own focusable element (its grid, tree or group), so
the list shares its split's keys with the controls around it. Enter and
Shift+Enter then leave a focused button or link to itself, as a click would (a
sidebar view, a header's Filter or New, a column header, a tutorial, a Try
again), unless it sits in one of the list's item rows (`role` row, treeitem or
option, or an `li`): a button there that a click left focused, such as the
row's checkbox, still leaves Enter to the list. Mark a button inside a row that
must answer Enter itself (a Retry on a row that loads more) `data-owns-enter`.
Moving the highlight with the arrows, j/k, Home or End, and extending the
selection with Shift+Arrow, bring the keyboard back into `element`, so Enter
opens the item the highlight lands on. A key that moves nothing (at either end,
or held while a page loads) does so only from a button or link whose hotkey
scope also holds the list: an open preview, a nested scope, keeps the keyboard
and its own keys, whether its text or one of its buttons has focus. Chat's rail
focuses its tree in `onNavigate`, so there a key at either end still brings it
back; only a move held while a page loads leaves it in the conversation.
A list's own `activation.shouldHandleKeyEvent` takes
precedence (Mail, Agents, Notifications); a list without either keeps Enter over
every control in its scope.

### Find in a list

`find/create-list-find-controller.ts` is Cmd+F over a list (flag
`find-in-view-lists`): it satisfies `FindBarController` for
`find/ListFindBar.tsx`, matches the rows' shown text, highlights the rows on
screen through the CSS Custom Highlight API (rows carry `data-list-find-key`,
which `ListViewport` and `StickyVirtualizer` set from `findKey`), and jumps by
scrolling, paging the list forward through its own `loadMore` (or
`loadThrough`, id-only gap pages) when a match is below the loaded rows. It
never refetches, filters or scrolls the list while typing.

A `reader` gives one `ListFindPager` per term over the list's own query.
Find is never exhaustive in one go: typing reads the first page, and each
later page is read only because a step came within five of the end of the
known matches, one page in flight at a time; the bar counts "3 of 50+" until
paging ends. Soup lists use `soupFindReader` (`lib/queries/soup/find.ts`: the
on-device cache, 500 rows at a time, when it evaluates the whole query, else
Soup GraphQL pages of 100 with each kind's text predicate). Register Cmd+F
with `useListFindHotkeys` on the scope the list's `useViewControlHotkeys`
uses; that hook moves the search box to Cmd+Shift+F.

`browser-test/list-find.browser.e2e.ts` runs the controller over a
100,000-row synthetic list that counts every request (scenarios S1-S11 and
S14 of the find test plan; each prints a `FIND-METRIC` line):
`bunx playwright test --config src/components/list/browser-test/playwright.config.ts list-find`.

## Applying the pattern

Inbox's model owns Signal/Noise/All admission, notification enrichment, read
facets, date grouping, and ordering.

Tasks' model composes the parent query, search results, and per-group
continuations before applying task predicates, sorting, grouping, and collapsed
group visibility.

Channels' model composes channel, direct-message, and recents sources, then
owns section partitioning, recents ordering, disclosure visibility, and
section-specific pagination. Full and slim rails render the same model.

## Open questions

- Define the smallest pull-based controller change without regressing focus and
  selection reconciliation.
- Decide how the custom GraphQL query adapter should participate in Solid
  Suspense consistently with TanStack Query.
- Confirm whether grouped cross-block navigation should prefetch only the
  focused group or advance into the next visible group first.
