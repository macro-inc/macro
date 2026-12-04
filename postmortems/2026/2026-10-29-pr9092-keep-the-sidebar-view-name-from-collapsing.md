---
pr: 9092
title: "fix(chat): keep the sidebar view name from collapsing"
date: 2026-10-29
area: "chat"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/sidebar-next/view-switcher.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/components/view-shell/browser-test/playwright.config.ts"
  - "apps/web/src/components/view-shell/browser-test/sidebar-title.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/sidebar-title.html"
  - "apps/web/src/components/view-shell/browser-test/sidebar-title.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(chat): keep the sidebar view name from collapsing

[#9092](https://github.com/macro-inc/macro/pull/9092), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

The Chat sidebar title collapsed to a single letter plus ellipsis even when
the navigation panel had leftover room. The view switcher used
`max-w-[calc(100%+0.5rem)]`; when the title row's width was indefinite, the
percentage resolved to 0 and the calc capped the trigger at 0.5rem.

MACRO-4294

## Fix

```
before: title width ↔ button max-width (cyclic) → calc(0 + 0.5rem) → "C…"
after:  header leftover is a real width; button is w-max, capped by max-w-full
```

Short names stay content-sized. Long names still ellipsize once the title row
is actually constrained.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/browser-test/playwright.config.ts`
- `apps/web/src/components/view-shell/browser-test/sidebar-title.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/sidebar-title.html`
- `apps/web/src/components/view-shell/browser-test/sidebar-title.tsx`

## Prior art

_not recorded_
