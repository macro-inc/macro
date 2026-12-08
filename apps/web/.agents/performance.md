# Performance

How to keep startup, restyles, and long lists fast. Details for
[startup bundle rules](../../../.agents/rules/web/startup-bundle.md), FE-45 in
[library rules](../../../.agents/rules/web/libraries.md), and FE-75 (solid) in
[solid rules](../../../.agents/rules/web/solid.md). Production traces of slow
flows: the `perf-investigation` skill.

## Startup bundle

- Load a view-sized, block, or modal component with `lazy()` from
  `@core/util/lazy` (default export) or `lazyNamed` from `@core/util/lazyNamed`
  (named export), and render it inside a `<Suspense>` with a skeleton fallback.

From `src/features/channel/Call/discussion/CallDiscussionContent.tsx`:

```tsx
import { lazy } from '@core/util/lazy'; // ✅ not `lazy` from 'solid-js'
import { lazyNamed } from '@core/util/lazyNamed';

const CallChat = lazy(() => import('../chat/CallChat'));
const ChannelCallPanel = lazyNamed(
  () => import('./ChannelCallPanel'),
  'ChannelCallPanel'
);
// …
<Suspense
  fallback={<Skeleton.List label="Loading discussion" variant="message" count={3} />}
>
```

- A route's view is lazy once, in `src/routes/lazy-route-views.ts`; the
  feature's `route-views.tsx` imports the view statically so preloading the
  route chunk loads all of it.

From `src/routes/lazy-route-views.ts`:

```ts
export const CalendarRouteView = lazyNamed(
  () => import('@app/features/calendar-view/route-views'),
  'CalendarRouteView'
);
```

From `src/features/calendar-view/route-views.tsx`:

```tsx
import { CalendarView } from './calendar-view'; // ✅ static: one chunk per route
import { CalendarViewSkeleton } from './calendar-view-skeleton';

// The view loads with this module, so preloading the route loads all of it.
export const CalendarRouteView = withAuth(() => {
  useViewRestoration();
  return <CalendarView route={calendarSplitRoute} />;
}, CalendarViewSkeleton);
```

```tsx
// ❌ in route-views.tsx: a second lazy() stays cold after the route preloads
const CalendarView = lazyNamed(() => import('./calendar-view'), 'CalendarView');
```

- Register the new view in `LIKELY_NEXT_VIEWS` (views a session likely opens
  next; web warms them at idle) or `OTHER_APP_VIEWS` (native also warms these,
  after the likely ones) at the bottom of `src/routes/lazy-route-views.ts`.
  `warmRouteViews()` in `src/routes/shells.tsx` calls each `.preload()` one at a
  time, skipping Save-Data connections and hidden tabs.
- Preload on intent with the component's `.preload()` (returned by `lazy()`,
  e.g. `CommandUniversalInput.preload()` in `src/features/command/CommandMenu.tsx`);
  a failed load is forgotten, so the next mount or preload retries.

## CSS selector cost

`scripts/costly-selectors.ts` fails the build (`vite.base.ts`) on selectors that
every element pays for on each whole-page restyle (theme switch, custom
property write on `<html>`). Two kinds:

- **Universal highlight pseudo-elements** (`::selection`, `::target-text`,
  `::highlight()`, …): set them on the element that owns the color; Chrome's
  highlight inheritance passes them to descendants.
- **Walks to the root** (descendant or `~` combinator) that Chrome's ancestor
  filter can't skip: the filter only sees ancestor ids, classes, attributes,
  and tags outside `:is()`/`:where()` lists, and `html`, `body`, `:root` are
  everyone's ancestors. Put a real ancestor class outside the list.

From `scripts/costly-selectors.test.ts`:

```css
/* ❌ flagged */
::selection
:root ::selection
:where(.a, .b) *
:where(.a *)
:is(.a *)
html[data-touch-device="true"] *
body *
.a ~ *

/* ✅ allowed */
:root::selection
.no-highlight-inheritance ::selection
.md *
:where(.md) *
[data-invert] *
#modal *
```

From `src/index.css` (selection tint on the subtrees that define `--color-ink`):

```css
:root::selection,
[data-theme-light]::selection,
[data-invert]::selection,
.no-highlight-inheritance ::selection {
  background-color: oklch(from var(--color-ink) l c h / 0.1);
}
```

- A subtree that redefines `--color-ink` restarts the tint on its root
  (`.fig-editor-theme::selection` in `block-fig/components/editor-theme.css`);
  use the `selection-root` utility when the ink varies per element.
- Tailwind: `[&_*]:` compiles to `.cls *` (filtered). `**:` compiles to
  `:is(.cls *)`, which walks from every element unless the variant also narrows
  the subject (`**:[[contenteditable]]:` is fine).

From `src/components/ui/components/CollapsedInput.tsx`:

```tsx
// ✅ `[&_*]:` rather than `**:`, whose `:is(& *)` Chrome tests against every element
<div class="pointer-events-none [&_*]:pointer-events-none! min-w-0 flex-1 truncate">
```

- A class that only ever sits on `<html>`/`<body>` (`.tauri-ios *`) passes the
  check but filters nothing: name `html` and restructure instead.
- Only a rule that must reach every element goes in `ALLOWED_COSTLY_SELECTORS`
  (`scripts/costly-selectors.ts`), with the reason.

## Long lists

- FE-45: virtualize with `virtua`.
- Rows in a virtual list reserve their final size on first paint: media gets
  width/height or `aspect-ratio`, and a loading placeholder matches the loaded
  height. Example: `MessageImageTile` / `MessageImagePlaceholder` in
  `src/features/channel/Media/MediaGrid.tsx` share `messageImageBox()`.
  Decorators in channel messages: [ui components](ui-components.md#editors-and-lexical-nodes).
- Walking a whole large query result (FE-75 (solid)): `unwrap` /
  `querySnapshot`, detailed in [solid](solid.md).

## Measuring

- Local: Chrome DevTools Performance panel on the running app
  ([debugging](debugging.md)).
- Production: the `perf-investigation` skill (Datadog traces by flow, platform,
  version). Instrument new flows per the `instrumentation` skill so they show up.
