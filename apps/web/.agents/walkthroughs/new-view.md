# New view or screen

Read when adding a new app view or screen, from its entry point to verification.

## 1. Choose the entry point

- Decide how people reach the view (sidebar, phone navigation, an existing view's tab, a menu, or a create action), and prefer growing an existing surface over adding a new one: [routing](../routing/overview.md).
- Ask how it behaves on phones unless that is obvious (FE-54): [mobile](../mobile/overview.md).

## 2. Lay out the feature folder

- Create `src/features/<name>/` with the layers it needs (`core/`, `queries/`, `primitives/`, `components/`, `views/`, `context/`), plus `route-views.tsx` and a `<name>-view-skeleton.tsx` at its root (FE-33).
- Don't create a folder for a single file (FE-73).
- Placement, imports, and composition rules: [architecture](../architecture/overview.md).

## 3. Add the route

- Add a `defineRoute` in `src/routes/routes.ts`, the route view in the feature's `route-views.tsx`, and a `<Route definition component loading>` under `appRoute` in `src/routes/app-router-view.tsx`: [routing](../routing/overview.md).
- For a route that claims `{ namespace: 'component' }`, also call `registerComponent` in `componentRegistry.tsx` so split panes can open it.
- Decide whether agents may open it (`info: OPEN_TO_AGENTS`): [routing](../routing/overview.md).
- Load the view lazily and add it to `LIKELY_NEXT_VIEWS` or `OTHER_APP_VIEWS`: [startup bundle](../performance/startup-bundle.md).
- Keep pane URL state in a search namespace that round-trips, with a stable route id (FE-51): [URL state](../routing/url-state.md).

```tsx
<Route
  definition={activityRoute}
  component={ActivityRouteView} // lazy export of the feature's route view
  loading={ActivityViewSkeleton} // ✅ own Suspense boundary and skeleton
/>
// ❌ no `loading`: the view suspends to an enclosing boundary
```

## 4. Build the desktop and mobile views

- Write `views/<name>.tsx` and `views/mobile/<name>.tsx` over shared state, switched once in the entry, with shared parts in `views/shared/` (FE-70 (mobile)): [mobile](../mobile/overview.md).
- Phone chrome, insets, and press feedback: [layout and chrome](../mobile/layout-and-chrome.md); sheets: [sheets](../mobile/sheets.md).
- Reactive state and composition: [solid](../solid/overview.md), [ui components](../ui-components/overview.md).
- Split panes and app shells: [layout](../routing/layout.md).

## 5. Wire the data

- Put queries and mutations in `queries/` and read them in the view behind a Suspense boundary you chose (FE-29), rendering pending, error, and empty states separately (FE-48): [data and queries walkthrough](data-and-queries.md), [data](../data/overview.md).

## 6. Frame it with the view shell, header, and skeleton

- Frame a collection with `ViewShell` and `ListHeader`, and a detail with its header: [view shell](../routing/view-shell.md).
- Header sizes, island order, and chrome actions (FE-75 (design-system)): [bars and headers](../design-system/bars-and-headers.md).
- Make the route's `loading` skeleton a `ViewSkeleton` with the view's title, tabs, and controls (FE-68): [loading states](../design-system/loading-states.md).

## 7. Trace the flow

- The route is already a `view.<route id>` flow; add `usePending` for each initial load and `beginInteraction` for in-view actions that mount content: [flows and tracing](../routing/flows-and-tracing.md).

## 8. Translate the copy

- Send every label, title, empty state, and `aria-label` through `t()`, with the English in `src/lib/i18n/locales/en/`: [i18n](../i18n/overview.md).
- Keep the wording minimal: [UI copy](../design-system/ui-copy.md).

## 9. Test and verify

- Unit-test `core/` and primitives with the `writing-typescript-unit-tests` skill: [testing](../testing/overview.md).
- Put browser specs only in suites CI runs (FE-81): [browser suites](../testing/browser-suites.md).
- From `apps/web`, run `bun run test <feature path>` and `bun run check`; from the repository root, run `just check`.
- Verify at desktop width and at 390px with touch emulation (`browser-verifier` subagent), and check the local trace (`live-debug` skill): [debugging](../debugging/overview.md).

## Check

- [ ] Reachable from a named entry point on desktop and phone.
- [ ] Route id stable; URL state round-trips; in a warm-up list; a `component` namespace route is registered in `componentRegistry.tsx`.
- [ ] Desktop and mobile views split at one entry switch; the mobile view reserves the top inset.
- [ ] Every Suspense boundary has a skeleton at the loaded shape; the route has `loading`.
- [ ] One connected `view.<route id>` trace with its `usePending` phases.
- [ ] All new text goes through `t()`.
- [ ] Tests pass; seen at desktop width and at 390px touch.
