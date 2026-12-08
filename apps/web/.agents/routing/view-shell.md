# View shell

Read when framing a collection view (a list with navigation and a detail), its header, its loading skeleton, or its Suspense boundaries.

`ViewShell`, `ViewSidebar`, and `ViewBreadcrumbs` come from `@app/components/view-shell`; `ListHeader` and `ListHeaderSearch` from `@app/components/view-shell/ListHeader`; `ViewSkeleton` from `@app/components/view-shell/ViewSkeleton`.

## Parts

- `ViewShell.Root` (`aside`, `main`, `detail`, `asidePreferenceKey`, `resizable`) holds the columns.
- `ViewShell.Aside` holds the view's navigation, usually `ViewSidebar`.
- `ViewShell.Main` holds `ViewShell.TopBar`, `ViewShell.Header`, and `ViewShell.Content`.
- `ViewShell.Detail` is the optional detail column, opened with `detailOpen`.
- **DO** use `ListHeader` as a list's top bar: the title, then islands that scroll in the remaining width, with `ListHeaderSearch` for its search.
- **DO** put collection controls in `ViewShell.Header` under the top bar; it also reserves the touch top inset.
- **DO** use `ViewBreadcrumbs` (`Root`, `Item`, `Button`, `Separator`, `Outlet`) for drill-down inside a view.
- **DO** give `ViewShell.Content` `class="flex flex-col"` when its children are `min-h-0 flex-1` scrollers; it is a block box, so they grow instead of scrolling.

```tsx
<ViewShell.Root
  asidePreferenceKey="passwords"
  resizable
  aside={{ preserveDuringResize: false }}
  main={{ preferredWidth: 480 }}
  detail={{ width: 520, min: 380, max: 900, whenNarrow: 'replace' }}
  detailOpen={!!selection()}
>
  <ViewShell.Aside>
    <VaultSidebar {...sidebarProps()} />
  </ViewShell.Aside>
  <ViewShell.Main>
    <ListHeader title={<ViewSidebar.Title caret={false}>{title()}</ViewSidebar.Title>}>
      <PasswordTypeControls {...typeControls()} />
    </ListHeader>
    <ViewShell.Content>{/* … */}</ViewShell.Content>
  </ViewShell.Main>
  <ViewShell.Detail class="border-l border-edge-muted">{/* … */}</ViewShell.Detail>
</ViewShell.Root>
```

## Sidebar spacing

- The `--sidebar-*` tokens own sidebar geometry; compose `ViewSidebar` slots instead of adding per-view padding or button size overrides.
- **DON'T** align trailing controls by their outer edges or offset a single icon; controls center on the sidebar's shared rails.
- **DO** use `--sidebar-action-inset` for a trailing control beside a separate selectable row.
- **DO** keep collection navigation on the left and search and filter actions on the right.

## Loading skeleton

- **DO** draw the route's `loading` view with `ViewSkeleton` (`Root`, `Sidebar`, `Main`, `Rows`, `Control`) at the same shape as the loaded view (FE-68).
- `withAuth` shows `RouteSkeleton` until sign-in is known.

```tsx
export function ActivityViewSkeleton() {
  return (
    <ViewSkeleton.Root asidePreferenceKey="activity" aside={false}>
      <ViewSkeleton.Main title="Activity" tabs={['Mine', 'Team']}>
        <ActivityFeedSkeleton label="Loading activity" count={10} />
      </ViewSkeleton.Main>
    </ViewSkeleton.Root>
  );
}
```

## Suspense boundaries

A query read suspends the nearest `<Suspense>` above it, so every view chooses its boundaries deliberately (FE-29).

- A route with `loading` gets its own `<Suspense>` around the route view; without `loading`, a suspended view falls through to the enclosing boundary and blanks more than itself.
- **DO** give every new route a `loading` skeleton.
- **DO** wrap each independently loading region inside the view (the list, the detail) in its own `<Suspense>` with a skeleton fallback at the loaded height.
- **DON'T** wrap the chrome or the router in a view's `<Suspense>`.
- **DON'T** leave a `<Suspense>` without a `fallback`.

```tsx
<Suspense fallback={<Skeleton.List label="Loading reviews" variant="entity" class="size-full px-2" />}>
  <SplitRouter.Outlet />
</Suspense>
```
