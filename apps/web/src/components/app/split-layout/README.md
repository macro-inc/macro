Splits tile like a window manager: any split can be split again beside
(left/right) or stacked (above/below), nested to any depth.

## Tiling

The split router owns the tiling as a tree (`lib/split-router/panes/layout-tree.ts`):
row and column splits whose leaves, depth-first, are the open panes in order.
`TiledSplits` renders desktop panes from it. Every pane stays in one keyed
list and is positioned absolutely at the rectangle `split-geometry.ts` solves,
so splitting or closing a neighbour never moves a pane's content to another
parent and remounts it. Keep it that way: don't nest a `Resize.Zone` per
split. Gutters reuse `Resize`'s `Gutter` and `moveHandleShares`; sizes live in
the tree but not in the URL. A split is at least `DEFAULT_SPLIT_MIN_WIDTH` wide
and, stacked, `DEFAULT_SPLIT_MIN_HEIGHT` tall (`splitContentSizing.ts`).
With desktop tabs, `SplitLayout` renders one `TiledSplits` per tab layer: the
live layer tiles as `router.layout()`, and a parked one keeps the tiles its
panes were parked in (`router.layoutOf`), so a background tab comes back
stacked as it was. Only the live layer reports its area or resizes.

A parked layer is CSS-hidden in the same document, so the browser's
background-tab throttling never reaches it: its views' effects, timers, rAF
and layout reads run at full rate. Each layer provides `PaneActivity`
(`pane-activity.ts`): `usePaneLive()` is false while parked (and the
`desktop-tabs-suspend` flag is on), and render leaves hold on it with
`holdWhileParked` (a held accessor stops tracking its source and catches up in
one batch on show), `createLiveInterval` and `whileLive`. Hold at render
leaves only, never stores, queries or session state, so data keeps syncing.
Correctness checks (mark-read, channel view records, document presence) read
`usePaneShown()`, which ignores the flag. A view with running work (an agent
turn, a call) calls `keepPaneMounted(busy)` so its tab is exempt from the tab
manager's idle discard (`PARKED_IDLE_MS`), as is a tab whose `useBeforeLeave`
guard reports unsaved work (`protectsWork`, an accessor the view passes only
where its guard protects a draft). An evicted tab's capture
carries its views' entry state (`withEntryStates`). View polls use
`usePanePoll` (`lib/queries/pane-poll.ts`): no interval while parked, one
refetch on show.

Data that only a parked view reads waits too, and evaluates once on show:
Soup lists and predicate queries defer through `createHiddenDeferral`'s
`live` option; a GraphQL query whose every `createBaseQuery` reader is parked
defers its cache rereads (`graphql-cache/exchange/parked-readers.ts`); a
parked markdown document holds its Loro mirror's remote reads
(`LoroManager.holdRemoteReads`; the doc keeps importing every update). A
query any live view (or the sidebar) also reads keeps evaluating, so global
state never waits.

Open beside a split with `beside: { split, side }` on `openWithSplit` or
`createNewSplit`; without it a new split is a full-height column at the end.
The new-split keys (`\`, `|`) and title-bar buttons open beside the active split.
`canAppendSplit()` checks room for that column and `canSplit(id, side)` for a
split along `side`'s axis, both against the area `TiledSplits` measured.
A Shift-click that also holds Option (Alt) opens below the split it came from:
`split-below-intent.ts` remembers the click, as `tab-layout/open-in-tab-intent.ts`
does for Cmd-click. Moving panes (swap left/right, mobile bring-to-front)
keeps the tiles and their sizes and changes which split shows where.
Bring-to-front activates the split at once and leaves the order to the
router's move. Inside an effect or a `batch`, `splits()` follows the router
only after the activation returns; while the router commits or runs a URL
navigation, the move itself waits. Never wait on the new order there
(`tests/stacked-panes.test.ts`).
Directional focus (`Shift+H/J/K/L`, `Shift+Arrow`) picks its target from the
tiles, not the pane order: `split-direction.ts` returns to the previously
active split when it borders that side, else the one level with the focused
split's centre, wrapping past the edge. A focused slider, or a control marked
`data-owns-arrow-keys` (the database grid, the slide stage and rail), keeps
`Shift+Arrow`: app hotkeys see keys before the focused element does.

Opening or closing a split changes its neighbours' widths, and their text
rewraps under an unchanged scrollTop. WebKit (Safari, iOS) has no CSS scroll
anchoring, so a scrolling view that holds a reading position calls
`keepScrollAnchorOnResize` (`@core/util/scrollAnchor`) on its scroll container,
as the markdown `Notebook` does. A click that opens a new split holds the
clicked element in place for a second (`layout.ts`, `holdScrollAnchor`); when
that element loses its box as its container narrows (a label a container query
hides), its anchor (`captureElementScrollAnchor`) follows the nearest ancestor
inside the scroll container that had a box at the click and still has one.

## Mobile header hosts

Composable views suppress the shared desktop header. On touch devices, a mounted
`MobileHeader` still needs the split header's left and right portal targets.
Keep that header mounted while a mobile header owner exists, and remove it when
the owner leaves without remounting the view.

## Native phone Back

`MobileSplitContainer` shares `createMobileBackNavigation` between the header,
Android system Back, and edge-swipe completion. Phone project details are one
page: Back skips obsolete same-project Overview/Tasks entries and returns to the
previous destination, preserving its scope, filters, and saved view. Direct links
without another destination replace the current entry with Projects. The browser
phone header uses the same operation. Touch tablets also keep a Projects fallback
when a direct project link has no history; existing tablet section history stays
unchanged. Detect project detail from route metadata,
not the shared `tasks` component id, so the list-only rule does not hide its caret.
A nested project task returns to its owning project before closing a pane,
including direct task links; leaving that project skips its already-closed tasks.
Separately opened tasks, other entries, and tablets retain pane-stack navigation.
Route swipes keep the current pane still
until completion because there is no second pane to reveal. Clear the swipe
transform before route Back, even when the route changes during a pane drag.

## Opt-in view restoration

`SplitLayoutProvider` owns a memory-only, account-scoped view-state store.
A view opts in by calling `useViewRestoration()` in its stable route component.
The default key comes from `viewRestorationKey`: Agents conversations normalize
to `agents`, and Tasks-hosted project routes use `projects` instead of `tasks`.
The mounted workspace re-registers when that key changes. Pass an explicit key
to override that grouping.

The hook captures its current location, route state, and entry-state slices in
a pre-navigation guard, including descendant route changes inside a mounted
workspace. It stages the snapshot with the navigation's `onCommit` callback,
so a refused, cancelled, failed, or superseded navigation cannot replace
the saved snapshot. Solid cleanup only unregisters the hook; it never saves state.

Ordinary rail, Go To, and mobile dock navigation sets `resume: true` on the existing
layout actions. Only opted-in views resume. A mounted view can supply its current
state directly, and the last focused instance wins when several splits show a view.
Explicit links and new-split actions stay fresh. Native dock navigation still
resets the pane stack. Search doesn't opt in: the rail, `/` and the dock
start a fresh session, and the rail and `/` bring forward a split already
showing it (`navigateToSidebarView`). Reload, sign-out,
and account changes retire the saved state. Views still unmount normally.

Desktop app switches skip a retained destination claimed by another pane or
its inline preview, opening the requested root view in the target pane instead.
Check router claims, including preview owners, before applying the snapshot;
do not bypass entity deduplication. Native dock stack replacement still resumes
the retained destination.

Views retain local context through `useEntryState` or `registerEntryStateCaptor`.
These slices restore through both pane Back/Forward and opted-in app switches;
route/schema state stays separate. Restores use the existing router, including
leave guards, middleware, URL updates, and single-owner content claims.

Resolve restoration keys and initial entry-state slices from the current router
entry, not the layout mirror: an outlet can mount before the mirror updates.
`SplitPanel` also resolves collection ownership from that entry's registered
component metadata. CRM supplies its own collection state, while Calls requires
the panel's `SoupViewContextProvider`; choosing the provider from the previous
mount lets the new route render without its required context.

The remaining notes below describe the original split layout.


SplitLayoutRouter is responsible for handling the routing of the splits.

url schema stays the same `app/<split_type>/<split_id>/<split_type>/<split_id>`


a `split_type` can either be a `BlockName` or the string literal `component`

`components` should get resolved by a `ComponentRegistry`

`resolveComponent` should resolve a component by its name, and parameters

`BlockOrchestrator` owns creating and destroying the blocks themselves.

`Blocks` can exist either mounted to a layout, another block, or completely detached

`LayoutManager` owns the layout state, which is managed through the url

`LayoutManager` must exist within the tree of a SolidRouter, while `BlockOrchestrator` can exist outside of it.

`LayoutManager::insertSplit(splitContent?: SplitContent)` should insert a new split into the layout, and return a `LayoutSplit` object handle to manage the split

Composable utilities should tie them together.

`LayoutManager::getSplit()` should return a `LayoutSplit` object which you can use to navigate the splits back and forth.

Each split should have a `SplitContext` with its own `LayoutSplit` object handle to manaipulate its own split

`LayoutSplit::goBack()` and `LayoutSplit::goForward()` should navigate the split back and forth

`LayoutSplit::replace(splitContent: SplitContent)` should replace the current split content with a new one, this will automatically apply to the splits history

TODO:
- [x] figure out what is wrong with split history. It will occasionally not work as expected
- [x] replace existing usages of blockLayout with the layoutManager
- [x] figure out some clean alternative to a global layout manager. Maybe passing it through context?
- [x] wrap all non block components with a SplitLayout Top Bar tha thas all the navigation buttons
- [x] port over nested block implementation to use block orchestrator
- [x] add a temporary settings menu to the global bottom bar
- [x] disable the right bar for now.
- [x] port over BlockRoute to the new SplitRoute
- [ ] fix instances of stripOtherBlocksFromUrl

Things that might be broken
- command menu will always open things in a new split
- query params are broken
- Browser history changes won't live update
- Right hand side panel has been temporarily removed
- No way to see channel notifications.

TODO AFTER:
- [ ] better resizing for panels, should resize based on the existing ratio
- [ ] need a split dialog (a dialog that is centered on the split)
- [ ] useBeforeLeave won't work as expected going forward, since we use the split layout as the source of truth.
      Lots of places use `isLeavingCurrentBlock` to run some side effects, we need to abstract this under the split
      Might need something like `useBeforeSplitClose` or `useBeforeBlockClose`

## Panel-owned slots

`withSplitPanelOwner(name, factory)` creates a resource in a root owned by the
split panel, not by the calling component, so it outlives the component: an
email opened from a list still pages through that list's data source after the
list has unmounted. A slot ends when its name is claimed again, when the panel
closes, or when the split moves to another view (`splitViewId`: the component
it shows, or the nearest one behind its content in history). The slot's root
closes over the view that created it, so a slot that outlived its view would
keep that view's DOM and subscriptions in memory.

## Priority collapse

Split headers and toolbars create their own controllers from
`src/components/priority-collapse/`. `layoutUtils.ts` keeps only the
split-specific header and toolbar registration wrappers; other rows register
with the shared controller directly.
