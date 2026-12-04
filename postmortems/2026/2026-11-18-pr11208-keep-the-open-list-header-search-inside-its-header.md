---
pr: 11208
title: "fix(search): keep the open list header search inside its header"
date: 2026-11-18
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/list-search.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(search): keep the open list header search inside its header

[#11208](https://github.com/macro-inc/macro/pull/11208), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The open search field in a desktop list header kept a fixed 224px width. When a header's other actions left less room than that, the actions row (which scrolls horizontally with a hidden scrollbar) overflowed and cut off the field's right end, usually including its close button; where focus scrolled the row instead, the leading filter buttons slid out of view. Measured on dev with the field open, before this change: Customers (Companies) lost 22px of the field at a 760px window and up to 39px between 640 and 960px (with its sidebar collapsed or docked); Tasks, Routines, Scheduling and the CRM Sales Tasks, Notes, Email and Calls tabs clipped the same way at some of those widths. Drive, Passwords, Calls and Email (whose wide field owns the header) never did.

## Fix

- `ListHeaderSearch` (`components/view-shell/ListHeader.tsx`): the open, non-wide field drops `shrink-0`, so it gives up width, down to its existing 96px minimum, before the actions row overflows. With room beside the actions it keeps its full 224px; the collapsed button and the wide mode are unchanged. Every other item in a list header's actions row is already `shrink-0` or bottoms out at its content width, so nothing else gets squeezed.
- The list search browser suite gains `?surface=header&width=<px>`, the real `ListHeader` with a row of actions beside the field, and a test that the open field stays whole, close button in view, in a narrow header and keeps its full width in a wider one. The fixture now loads the app font so its geometry doesn't depend on the machine's fallback font.
- `apps/web/AGENTS.md` and `docs/agent-guide/ui-conventions.md` describe the narrowing.

Phone and tablet layouts are unaffected: list headers are desktop only, and Customers' touch header is its own.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/list-search.tsx`

## Prior art

_not recorded_
