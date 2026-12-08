# Layout

Read when choosing a route's app shell, opening content in a split, reading a view's pane, guarding a pane against leaving, or keeping view state across navigation.

## App shells

The router picks each route's shell from its parent route.

- `AuthShell` under `authRoute`: sign-in, onboarding, and invites, with no app chrome.
- `FocusedShell` under `publicRoute`: booking links and other focused public pages.
- `AppShell` under `appRoute`: app providers, the split layout, and app chrome.
- **DO** put a new app view under `appRoute`.
- **DO** put a page that must skip login outside `appRoute`, as `formRespondRoute` is.
- **DON'T** import a view statically into a shell or other shared hub; views load lazily.

## Split layout

Desktop panes tile like a window manager: a tree of row (side by side) and column (stacked) splits owned by the split router.
Phones show one pane.

- **DO** open content with `globalSplitManager()?.openWithSplit(content, options)` from `@app/signal/splitLayout`.
- **DO** pass `beside: { split, side }` to open beside or below a split; without it, a new split is a full-height column at the end.
- **DO** check room with `canAppendSplit()` or `canSplit(id, side)` before offering a new split.
- **DON'T** nest a `Resize.Zone` per split; every pane stays in one keyed list so splitting or closing a neighbor never remounts it.
- **DO** call `keepScrollAnchorOnResize` (`@core/util/scrollAnchor`) on the scroll container of a view that holds a reading position; WebKit has no CSS scroll anchoring, and opening a split rewraps neighbors' text.

```ts
globalSplitManager()?.openWithSplit(
  { type: 'component', id: projectRouteId({ id, section: 'overview' }) },
  { preferNewSplit: newSplit }
);
```

## The view's pane

- **DO** read the view's pane with `useSplitPanel()` from `@components/app/split-layout/layoutUtils` (`useSplitPanelOrThrow()` when it must exist).
- **DO** put desktop header content in `SplitHeaderLeft` and `SplitHeaderRight`.
- **DO** use `MobileHeader` in a mobile view instead; read [mobile layout and chrome](../mobile/layout-and-chrome.md).
- **DO** create a resource that must outlive its component (an email's pager over the list it came from) with `withSplitPanelOwner(name, factory)`; it ends when the name is claimed again, the panel closes, or the split shows another view.

## Leave guards

- **DO** guard unsaved work with `useBeforeLeave(guard, options)` from `@app/lib/split-router`; it runs when a navigation leaves the route, closes its pane, or changes a watched search namespace.
- Return `false`, or a promise of `false`, to keep the pane where it is.
- **DO** pass `descendants: true` when opening or replacing a child route also leaves an unsaved draft.
- **DO** stage side effects that must run only after the navigation commits with `context.onCommit(callback)`, capturing outgoing state while the guard runs.
- **DON'T** treat cleanup as a leave: Solid cleanup only unregisters the guard.
- Routes that share a `mountKey` count as one route; moving between them doesn't leave.

```tsx
let guard: () => Promise<boolean> = async () => true;
useBeforeLeave(() => guard());
```

## Keep view state across navigation

- **DO** keep per-entry local state (a scroll target, an expanded row) with `useEntryState(key, { default })` from `@components/app/split-layout/entry-state`; it restores on pane Back and Forward.
- **DO** opt a view into resuming where the user left it with `useViewRestoration()` in its stable route component; rail, Go To, and dock navigation then resume it.
- Restoration is memory-only and per account: reload, sign-out, and account changes retire it.
- **DO** resolve restoration keys and initial entry state from the current router entry, not the layout mirror; an outlet can mount before the mirror updates.
- Split routes mount before Solid Router updates its location: wait for a location match before acting on missing query parameters.

```tsx
const [search, setSearch] = useEntryState('routines.search', { default: '' });
```
