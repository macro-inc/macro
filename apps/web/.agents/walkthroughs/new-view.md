# New view or screen

Walks a new app view from entry point to verification. Each step links the doc
that owns the detail; reference feature: `src/features/activity`.

## 1. Entry point first

- Decide how people reach it (sidebar, phone navigation, an existing view's
  tab, menu, or create action) and prefer growing an existing surface:
  [routing and views](../routing-and-views.md#entry-points).
- Ask how it behaves on phones unless obvious (FE-54).

## 2. Feature folder

- Lay it out per FE-33
  ([frontend feature architecture](../../../../docs/architecture/frontend-features.md)):
  `core/`, `queries/`, `primitives/`, `components/`, `views/`, `context/`,
  plus `route-views.tsx` and a `*-view-skeleton.tsx` at the root, as
  `features/activity` has. FE-73: no single-file folders.
- Folder and composition conventions: [architecture](../architecture.md).

## 3. Route

- Add a `defineRoute` in `src/routes/routes.ts`, the route view in the
  feature's `route-views.tsx`, a `<Route definition component loading>` under
  `appRoute` in `src/routes/app-router-view.tsx`, and, for a view claimed as
  `component`, `registerComponent` in `componentRegistry.tsx`: [routing and views](../routing-and-views.md#routes).
- Load it lazily from `src/routes/lazy-route-views.ts` and add it to
  `LIKELY_NEXT_VIEWS` or `OTHER_APP_VIEWS`:
  [performance](../performance.md#startup-bundle).
- URL state as a search namespace that round-trips (FE-51); decide agent access
  per [`src/routes/AGENTS.md`](../../src/routes/AGENTS.md).

From `src/routes/app-router-view.tsx` (`ActivityRouteView` is the lazy export
from `lazy-route-views.ts`):

```tsx
<Route
  definition={activityRoute}
  component={ActivityRouteView}
  loading={ActivityViewSkeleton} // ✅ own Suspense boundary and skeleton
/>
// ❌ no `loading`: the view suspends to an enclosing boundary
```

## 4. Desktop and mobile views

- FE-70 (mobile): `views/<name>.tsx` and `views/mobile/<name>.tsx` over shared
  state, switched once in the entry; shared parts in `views/shared/`
  ([platform views](../../../../docs/architecture/frontend-features.md#platform-views)).
- Phone chrome, sheets, insets, and press feedback: [mobile](../mobile.md).
- Composition and Solid patterns: [solid](../solid.md),
  [ui components](../ui-components.md).

## 5. Data

- Queries and mutations in `queries/`, read in the view with a deliberate
  Suspense boundary (FE-29) and pending/error/empty states handled separately
  (FE-48): [data and queries](data-and-queries.md), [data](../data.md).

## 6. View shell, header, and skeleton

- Frame a collection with `ViewShell` and `ListHeader`; a detail with its
  header: [routing and views](../routing-and-views.md#view-shell).
- Header sizes, island order, and FE-75 (design-system) chrome actions:
  [design system](../design-system.md#bars-and-headers).
- The route's `loading` skeleton is a `ViewSkeleton` with the view's title,
  tabs, and controls (FE-68):
  [design system](../design-system.md#loading-states-fe-68).

## 7. Flow tracing

- The route is already a `view.<route id>` flow; add `usePending` for each
  initial load and `beginInteraction` for in-view actions that mount content:
  [routing and views](../routing-and-views.md#flows-and-tracing),
  `instrumentation` skill.

## 8. Copy and i18n

- Every label, title, empty state, and `aria-label` through `t()` with English
  in `src/lib/i18n/locales/en/`: [i18n](../i18n.md). Copy rules:
  [design system](../design-system.md#ui-copy).

## 9. Tests and verification

- Unit-test `core/` and primitives per the `writing-typescript-unit-tests`
  skill and [testing](../testing.md); browser specs only in CI-wired suites
  (FE-81).
- Run `bun run test <feature path>` and `bun run check` from `apps/web`, and
  `just check` from the repo root.
- Verify in a browser at desktop width and at 390px with touch emulation
  (`browser-verifier` subagent, [debugging](../debugging.md)); check the local
  trace (`live-debug` skill).

## Check

- [ ] Reachable from a named entry point on desktop and phone.
- [ ] Route id stable; URL state round-trips; registered in
      `componentRegistry.tsx` and a warm-up list.
- [ ] Desktop and mobile views split at one entry switch; the mobile view
      reserves the top inset.
- [ ] Every Suspense has a skeleton at the loaded shape; the route has `loading`.
- [ ] One connected `view.<route id>` trace with its `usePending` phases.
- [ ] All new text translated through `t()`.
- [ ] Tests pass; seen at desktop width and 390px touch.
