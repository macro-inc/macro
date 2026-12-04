---
pr: 11247
title: "fix(reviews): make room in the list header instead of hiding Search"
date: 2026-11-18
area: "reviews"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/features/reviews-view/browser-test/header.browser.e2e.ts"
  - "apps/web/src/features/reviews-view/browser-test/header.html"
  - "apps/web/src/features/reviews-view/browser-test/header.tsx"
  - "apps/web/src/features/reviews-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/reviews-view/browser-test/vite.config.ts"
  - "apps/web/src/features/reviews-view/components/ReviewsStatusTabs.tsx"
  - "apps/web/src/features/reviews-view/reviews-view.tsx"
  - "apps/web/src/features/reviews-view/views/ReviewsListHeader.tsx"
  - "apps/web/src/lib/core/signal/create-label-collapse.ts"
  - "docs/agent-guide/tasks.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(reviews): make room in the list header instead of hiding Search

[#11247](https://github.com/macro-inc/macro/pull/11247), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The desktop Reviews header gives its title its full width first: the scope name (for example "Involves me", 94px) plus the Open / Closed / All status tabs (254px). Its actions get what is left: Filter, List/Board, Sort, New and Search, about 316px with search closed. Measured on dev with search closed, the actions overflowed their row at every width up to 1024px with the sidebar docked (by 160px at 640, 133px at 860, 64px at 960). With the sidebar collapsed they overflowed at 640 and 760px. Wherever they overflowed, the Search button was cut off, leaving Cmd/Ctrl+F as the only way to search.

## Fix

The header uses the shared `createLabelCollapse` (`@core/signal/create-label-collapse`, already used by Email's phone reply buttons). Given the order "tabs, then scope", it:

- gives up one step at a time until the actions row fits: first the status tabs show only their icons, then the scope name hides;
- recomputes from "nothing given up" on every width change, so labels are back wherever they fit, whichever way the pane was resized;
- does this synchronously before the browser paints.

```
labelled tabs + scope  ──overflow──▶  icon-only tabs + scope  ──overflow──▶  icon-only tabs, no scope
```

This follows the existing rules. For header tabs, the design-system rule and the `Tabs` docs say to go `iconOnly` first to collapse a narrow header. For the location breadcrumb, Email's header hides it beside its tabs below 640px. Search and New stay visible throughout.

`createLabelCollapse` measured again only when its row's width or its order changed. Opening the search, or the filter count changing with the status, resizes a control inside the row without changing the row's width. A new opt-in `watchContent` option observes the row's children for that and measures on the next frame. Its existing caller does not pass it, so that code path is unchanged.

I chose `createLabelCollapse` over the split header's `PriorityCollapse` for two reasons:

- `PriorityCollapse` expands by trial and then skips retries until the row grows 12px. Its required width comes from a max-content inner element, and the end-aligned actions row has none. So after the search closed, the tabs would keep their icons until the pane grew.
- It evaluates on the next animation frame, while `createLabelCollapse` settles width changes before paint.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/reviews-view/browser-test/header.browser.e2e.ts`
- `apps/web/src/features/reviews-view/browser-test/header.html`
- `apps/web/src/features/reviews-view/browser-test/header.tsx`
- `apps/web/src/features/reviews-view/browser-test/playwright.config.ts`
- `apps/web/src/features/reviews-view/browser-test/vite.config.ts`

## Prior art

_not recorded_
