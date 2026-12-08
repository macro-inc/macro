# Routing and views

Routes, URL state, app shells, split panes, the view shell, Suspense
boundaries, entry points, and view tracing. Details behind
[`startup-bundle.md`](../../../.agents/rules/web/startup-bundle.md),
FE-51 in [`data.md`](../../../.agents/rules/web/data.md), FE-29 in
[`ui.md`](../../../.agents/rules/web/ui.md), FE-68 in
[`design-system.md`](../../../.agents/rules/web/design-system.md), and the root
[`observability.md`](../../../.agents/rules/observability.md).
Step by step: [new view](walkthroughs/new-view.md).

## Routes

- Every route is a `defineRoute` in `src/routes/routes.ts`
  (`@app/lib/split-router`) and is mounted as a `<Route definition component
  loading>` in `src/routes/app-router-view.tsx` (`appRouteElements`).
- `id` is the route's identity in URLs, saved layouts, and traces
  (`view.<route id>`); pick it once. Most app views use `view-<name>`.
- `claim` names what the pane shows (`{ namespace: 'component', id }` for a
  view, `{ namespace: 'block', id }` for an item); `remountKey` rebuilds the
  view when the entity changes; routes sharing `mountKey` keep one mounted view.
- The feature's `route-views.tsx` exports the route view (`ActivityRouteView`
  in `features/activity/route-views.tsx`): `withAuth`, `usePageViewTracking`,
  URL state, and host callbacks around the feature view. `AppView`
  (`components/app/split-layout/split-router/app-route-shell.tsx`) does tracking and detail gating for list hosts.
- Lazy loading, `LIKELY_NEXT_VIEWS` / `OTHER_APP_VIEWS`, and the static import
  inside `route-views.tsx`: [performance](performance.md#startup-bundle).
- Agent access (`info: OPEN_TO_AGENTS`) and its server table:
  [`src/routes/AGENTS.md`](../src/routes/AGENTS.md).
- Split content of type `component` (`openWithSplit({ type: 'component', id })`,
  `RedirectSplit`) resolves through `registerComponent` in
  `src/components/app/split-layout/componentRegistry.tsx`; register every view
  whose route claims `{ namespace: 'component' }` there too.

## Route ids and URL state (FE-51)

- Pane URL state is a search namespace: a `{ namespace, schema, defaults }`
  object read with `createSearchParams`, listed in the route's `search`.
- Write transient changes with `{ history: 'replace' }`.
- A renamed path keeps the old one in `aliases` (`routineCreateRoute`).
- A retired route keeps its `defineRoute` and redirects in
  `components/app/split-layout/split-router/app-middleware.ts` (`crmRetiredDatabaseRoute`,
  `isCrmRetiredDatabasesRoute`); never delete an id saved layouts may hold.

From `src/features/activity/activity-search.ts` and `route-views.tsx`:

```ts
export const activitySearch = {
  namespace: 'activity',
  schema: z.object({ scope: z.enum(['mine', 'team']) }),
  defaults: { scope: 'mine' as ActivityScope },
};
// …
const [search, setSearch] = createSearchParams(activitySearch);
<MyActivityView
  scope={search.scope}
  onScopeChange={(scope) => setSearch({ scope }, { history: 'replace' })}
/>
```

## App shells

- `src/routes/shells.tsx`: `AuthShell` under `authRoute` (sign-in, onboarding,
  invites; no chrome), `FocusedShell` under `publicRoute` (booking links),
  `AppShell` under `appRoute` (split layout). The split and what each shell may
  hold are in the startup-bundle rule; a new app view goes under `appRoute`.
- Pages that must skip login live outside `appRoute` (`formRespondRoute`).

## Split layout and panes

- Desktop panes tile as a tree owned by the split router:
  [split layout](../src/components/app/split-layout/README.md),
  [split router](../src/lib/split-router/README.md) (leave guards, layouts,
  removed entries).
- A view reads its pane with `useSplitPanel()` (`layoutUtils.ts`) and puts
  header content in `SplitHeaderLeft` / `SplitHeaderRight`; a mobile view uses
  `MobileHeader` instead ([mobile](mobile.md#layout-and-chrome)).
- Open content with `globalSplitManager()?.openWithSplit(content, options)`
  (`features/activity/open-entity-in-split.ts`); views take `onOpen` from the
  route view rather than importing navigation.
- Phones show one pane ([mobile](mobile.md)).

## View shell

`src/components/view-shell/` (`@app/components/view-shell`) frames
collection views; spacing tokens in its
[README](../src/components/view-shell/README.md).

- `ViewShell.Root` (`aside`, `main`, `asidePreferenceKey`) → `ViewShell.Aside`
  (navigation, usually `ViewSidebar`) and `ViewShell.Main` → `ViewShell.TopBar`,
  `ViewShell.Header`, `ViewShell.Content`, optional `ViewShell.Detail`.
- `ViewShell.Content` is a block box: give it `class="flex flex-col"` when its
  children are `min-h-0 flex-1` scrollers, or they grow instead of scrolling.
- `ListHeader` is a list's top bar: title, then islands that scroll in the
  remaining width; `ListHeaderSearch` for its search.
- `ViewShell.Header` holds collection controls under the top bar and reserves
  the touch inset (`features/reviews-view/reviews-view.tsx`).
- `ViewBreadcrumbs` (`Root`, `Item`, `Button`, `Separator`, `Outlet`) for
  in-view drill-down (`features/crm/views/record-detail.tsx`).
- `ViewSkeleton` (`Root`, `Sidebar`, `Main`, `Rows`, `Control`) draws the
  route's `loading` view at the same shape:
  [design system](design-system.md#loading-states-fe-68).
- Header sizes and island order: [design system](design-system.md#bars-and-headers).

## Suspense boundaries for views

- FE-29: a route with `loading` gets its own `<Suspense>` (`RouteView` in
  `lib/split-router/solid/outlet.tsx`); without `loading`, a suspended view
  falls to the enclosing boundary. Give every new route a `loading` skeleton
  (`ActivityViewSkeleton`).
- Inside the view, wrap each independently loading region (list, detail) in
  its own `<Suspense>` with a FE-68 fallback; never wrap chrome or the router.
- `withAuth` shows `RouteSkeleton` until sign-in is known.

## Entry points

- Every new view shows how you get there: desktop sidebar
  (`components/app/sidebar-next/nav-items.ts`, gates in
  `use-nav-item-gates.ts`, hotkey `TOKENS.sidebar.goTo.*`), phone navigation
  (`components/app/mobile/mobile-nav-views.ts`, `mobile-dock-views.ts`), or an
  existing view's tab, menu, or create action.
- Grow an existing surface (a tab, a section, a side panel section) before
  adding a separate screen.
- Ask how the view behaves on phones unless obvious (FE-54).

## Flows and tracing

Owner: `instrumentation` skill
([Frontend view loading](../../../.agents/skills/instrumentation/SKILL.md#frontend-view-loading)).
API: `@app/observability/flow`.

- Every routed view is already a `view.<route id>` `<TraceFlow>`; add phases,
  not a root.
- `usePending(name, accessor)` right after each initial query, reading status
  only (`isLoading`, a state tag), never `query.data`.
- `<TraceFlow name>` around an independently loaded subtree, inside its
  Suspense; `key` restarts it for a new entity in place.
- `useFlow().task(name, async (span) => …)` for imperative loads;
  `<OutsideFlow>` for content nobody waits for.
- `beginInteraction('feature.action')` for an in-view action that mounts
  content, `.end()` in a `finally` (`email-view-context.tsx`, `email.tab`).
- Static names; attributes are ids, categories, and counts only.

From `src/features/activity/views/my-activity-view.tsx`:

```tsx
const state = createMyActivityState(context, () => props.scope);
usePending('activity.feed', () => state.feed().t === 'loading');
usePending(
  'activity.overview',
  () => props.scope !== 'team' && state.overview().t === 'loading'
);
```

Check: the route has an id, `loading` skeleton, URL state that round-trips, an
entry point, and one connected `view.<route id>` trace with its phases.
