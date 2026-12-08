# Startup bundle

Read when adding a view, block, or modal, importing into an app-wide module, or changing what loads before the first screen.

Everything statically reachable from `src/index.tsx` downloads and runs before the first screen paints.
Keep that graph small: views, block components, and modals load on demand.

## Load components lazily

- **DO** use `lazy` from `@core/util/lazy` for a default export and `lazyNamed` from `@core/util/lazyNamed` for a named one.
- **DO** render a lazy component inside a `<Suspense>` with a skeleton fallback.
- **DON'T** use `lazy` from `solid-js`: its instances share one load owned by the first to render, so unmounting that one mid-load leaves the others blank for good (ast-grep `ts/tsx-no-solid-lazy`).
- **DON'T** statically import a view, block component, or modal into a shared hub: `Root`, `Layout`, `AppProviders`, `componentRegistry`, `app-router-view`, `routes/shells.tsx`, a block `definition.ts`, or Lexical `init.ts`.

```tsx
import { lazy } from '@core/util/lazy'; // ✅ not `lazy` from 'solid-js'
import { lazyNamed } from '@core/util/lazyNamed';

const CallChat = lazy(() => import('../chat/CallChat'));
const ChannelCallPanel = lazyNamed(() => import('./ChannelCallPanel'), 'ChannelCallPanel');
// …
<Suspense fallback={<Skeleton.List label="Loading discussion" variant="message" count={3} />}>
  <CallChat />
</Suspense>
```

## One lazy boundary per route

- **DO** make a route's view lazy exactly once, in `src/routes/lazy-route-views.ts`.
- **DO** import the view statically inside the feature's `route-views.tsx`, so preloading the route loads all of it in one chunk.
- **DON'T** add a second `lazy()` inside `route-views.tsx`: warm-up and preload fetch only the route's chunk, so the inner one stays cold (ast-grep `tsx-route-views-static-view`).
- Keep a second boundary only for a rarely picked view, with an `ast-grep-ignore` comment that says why.

```ts
// src/routes/lazy-route-views.ts
export const CalendarRouteView = lazyNamed(
  () => import('@app/features/calendar-view/route-views'),
  'CalendarRouteView'
);
```

```tsx
// <feature>/route-views.tsx
import { CalendarView } from './calendar-view'; // ✅ static: one chunk per route
import { CalendarViewSkeleton } from './calendar-view-skeleton';

export const CalendarRouteView = withAuth(() => {
  useViewRestoration();
  return <CalendarView route={calendarSplitRoute} />;
}, CalendarViewSkeleton);
```

```tsx
// ❌ in route-views.tsx: stays cold after the route preloads
const CalendarView = lazyNamed(() => import('./calendar-view'), 'CalendarView');
```

## Warm and preload

- **DO** add every new app view to `LIKELY_NEXT_VIEWS` or `OTHER_APP_VIEWS` at the bottom of `src/routes/lazy-route-views.ts`.
- The web app warms `LIKELY_NEXT_VIEWS` at idle, one `.preload()` at a time; the native apps warm both lists back to back.
- Warm-up skips Save-Data connections and waits for a hidden tab to become visible.
- **DO** preload on intent (hover, focus, first keystroke) with the `.preload()` that `lazy()` returns.
- A failed load is forgotten, so the next mount or `.preload()` retries.

```ts
const prepareComposer = async () => {
  try {
    loading ??= CommandUniversalInput.preload();
    await loading;
    ready = true;
  } catch {
    loading = undefined;
  }
};
```

## Build limits

The build fails on any of these; split the file, never raise the limit.

- A file over CloudFront's 10 MB compression limit.
- A code chunk without a source map, or a source map over PostHog's 25 MB limit.
- Startup chunks that import each other in a cycle.
- `startupChunks()` in `vite.base.ts` cuts each entry's code into `STARTUP_PART_CODE_BYTES` parts along import order (`vendor-<n>`, `api-schemas-<n>`, `startup-<entries>-<n>`) and moves only modules an entry already imports.
- **DON'T** use Rolldown's `maxSize` for startup groups.

## Service worker

- **DON'T** register an asset-caching service worker.
- `public/sw.js` stays at its URL only to clear old caches and unregister itself; it never intercepts requests.
