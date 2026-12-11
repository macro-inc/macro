---
description: "Keep the web startup bundle small: views, blocks, and modals load lazily."
paths:
  - "apps/web/index.html"
  - "apps/web/vite.*"
  - "apps/web/public/sw.js"
  - "apps/web/src/index.tsx"
  - "apps/web/src/routes/**"
  - "apps/web/src/features/*/route-views.tsx"
  - "apps/web/src/features/*/index.ts"
  - "apps/web/src/features/*/definition.ts"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/AppProviders.tsx"
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/init.ts"
globs: "apps/web/index.html,apps/web/vite.*,apps/web/public/sw.js,apps/web/src/index.tsx,apps/web/src/routes/**,apps/web/src/features/*/route-views.tsx,apps/web/src/features/*/index.ts,apps/web/src/features/*/definition.ts,apps/web/src/components/app/Layout.tsx,apps/web/src/components/app/AppProviders.tsx,apps/web/src/components/app/split-layout/componentRegistry.tsx,apps/web/src/lib/core/component/LexicalMarkdown/init.ts"
alwaysApply: false
---

# Startup bundle

- Everything statically reachable from `src/index.tsx` runs before the first screen.
  Views, block components, and modals load through `lazy()` from `@core/util/lazy`
  (never Solid's: its instances share one load, so unmounting the first mid-load blanks
  the rest; ast-grep `ts/tsx-no-solid-lazy`) or `lazyNamed` inside a `<Suspense>`.
  Never import one statically into a shared hub (`Root`, `Layout`, `AppProviders`,
  `componentRegistry`, `app-router-view`, `routes/shells.tsx`, block `definition.ts`,
  Lexical `init.ts`).
- A `route-views.tsx` imports its view statically: warm-up and preload fetch only the
  route's chunk, so a second `lazy()` stays cold. Keep one only for a rarely picked
  view, with an `ast-grep-ignore` saying why (ast-grep `tsx-route-views-static-view`).
- Add a new app view to `LIKELY_NEXT_VIEWS` (web warms them at idle) or
  `OTHER_APP_VIEWS` (native also warms these) in `routes/lazy-route-views.ts`.
- `app-router-view.tsx` picks each route's shell (`routes/shells.tsx`): `authRoute`
  pages and booking links have no chrome; `appRoute` renders `AppShell`
  (`AppProviders`, `SplitLayoutProvider`, `AppChrome`, split content). `AppChrome`
  stays independent of page selection; app-only state goes in `AppProviders`, and
  `Root` keeps only what every page or call needs.
- `index.html` paints a boot shell (theme background, rail, desktop content card; no
  app content) that the first shell dismisses (`dismissBootShell`); keep its rail
  width and inset in step with `SidebarRail` and `SplitLayout`.
- Read a supported iOS notification launch intent before mounting the router; startup
  payload validators use the compact generated push-schema entry, not the full bundle.
- Never register an asset-caching service worker. `public/sw.js` stays at its URL to
  clear old caches and unregister; it never intercepts requests.
- The build fails on a file over CloudFront's 10 MB compression limit, a code chunk
  without a source map, a map over PostHog's 25 MB limit, or startup chunks importing
  each other in a cycle: split files, never raise limits. `startupChunks()` in
  `vite.base.ts` cuts each entry's code into `STARTUP_PART_CODE_BYTES` parts along
  import order (`vendor-<n>`, `api-schemas-<n>`, `startup-<entries>-<n>`) and moves only
  modules an entry already imports; never use Rolldown's `maxSize` for startup groups.
  Maps leave out the text of generated sources (`generatedSourcesOutOfMaps()`): parts
  are cut by code bytes, and one generated module cannot be split.
