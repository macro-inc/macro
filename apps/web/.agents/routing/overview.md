# Routing

Read when adding, renaming, or changing a route, a route view, or how users reach a view.

## Define a route

- **DO** define every route with `defineRoute` (`@app/lib/split-router`) in the route table `src/routes/routes.ts`.
- **DO** mount it as `<Route definition component loading>` in `appRouteElements` in `src/routes/app-router-view.tsx`.
- **DO** pick the `id` once: it is the route's identity in URLs, saved layouts, and traces (`view.<route id>`); most app views use `view-<name>`.
- **DO** set `claim` to what the pane shows: `{ namespace: 'component', id }` for a view, `{ namespace: 'block', id }` for an item.
- **DO** set `remountKey` when the view must rebuild for a new entity; routes that share a `mountKey` keep one mounted view.
- **DO** list the route's URL state namespaces in `search` (or `'*'`); see [URL state](url-state.md).
- **DO** give every new route a `loading` skeleton.

```ts
export const driveCallRoute = defineRoute({
  info: OPEN_TO_AGENTS,
  id: 'drive-call',
  path: 'call/:callId',
  params: z.object({ callId: z.string().min(1) }),
  search: [callDetailSearch.namespace],
  remountKey: ({ callId }) => callId,
  claim: ({ callId }) => ({ namespace: 'block', id: `call:${callId}` }),
  toReference: ({ callId }) => uuidRouteReference(callId, 'call'),
});
```

```tsx
<Route definition={activityRoute} component={ActivityRouteView} loading={ActivityViewSkeleton} />
```

## Route views

Each feature exports its route views from `route-views.tsx`.
A route view wraps the feature view in `withAuth`, page-view tracking, URL state, and host callbacks, so the feature view stays free of routing.
Import `withAuth`, `usePageViewTracking`, `AppView`, and `RedirectSplit` from `@components/app/split-layout/split-router/app-route-shell`.

- **DO** pass host callbacks such as `onOpen` from the route view; feature views don't import navigation.
- **DO** import the feature view statically inside `route-views.tsx`; the route view is the lazy chunk.
- **DO** add a new app view to `LIKELY_NEXT_VIEWS` (web warms these at idle) or `OTHER_APP_VIEWS` (native warms these too) in `src/routes/lazy-route-views.ts`.
- `AppView` does page-view tracking and detail gating for list hosts.

```tsx
function TrackedActivityView() {
  usePageViewTracking('activity');
  const [search, setSearch] = createSearchParams(activitySearch);
  return (
    <MyActivityView
      scope={search.scope}
      onScopeChange={(scope) => setSearch({ scope }, { history: 'replace' })}
      onOpen={openEntityInSplit}
    />
  );
}

export const ActivityRouteView = withAuth(() => <TrackedActivityView />);
```

## Component content

Split content of type `component` (`openWithSplit({ type: 'component', id })`, `RedirectSplit`) resolves through `registerComponent` in the split layout's component registry.

- **DO** register every view whose route claims `{ namespace: 'component' }` there too.

```tsx
registerComponent('activity', () => <ActivityRouteView />);
```

## Agent access

- Routes are closed to agent navigation (`macro.ui.open`) unless their definition has `info: OPEN_TO_AGENTS`.
- **DO** regenerate the server's route table after changing `OPEN_TO_AGENTS`: from `apps/web`, run `UPDATE_AGENT_ROUTE_TABLE=1 bun run test -- src/features/agent-navigation`.
- **DO** run `bun run test src/routes src/features/agent-navigation` after any route change.

## Entry points

Every new view shows how a user gets there.

- **DO** add at least one entry point: the desktop sidebar (`nav-items.ts`, gated in `use-nav-item-gates.ts`, with a `TOKENS.sidebar.goTo.*` hotkey), phone navigation (`mobile-nav-views.ts`, `mobile-dock-views.ts`), or an existing view's tab, menu, or create action.
- **DO** grow an existing surface (a tab, a section, a side panel section) before adding a separate screen.
- **DO** ask how the view behaves on phones unless it is obvious (FE-54).

Check: the route has an id, a `loading` skeleton, URL state that round-trips, an entry point, and one connected `view.<route id>` trace with its phases.
