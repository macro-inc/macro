---
pr: 11243
title: "fix(search): drop New's label in narrow headers so the search fits"
date: 2026-11-18
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ViewCreateButton.tsx"
  - "apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/list-search.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(search): drop New's label in narrow headers so the search fits

[#11243](https://github.com/macro-inc/macro/pull/11243), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Now that the open list header search narrows to fit (down to 96px), one header still cut it off. In Customers (Companies) the open field's end and its close button were clipped by 14px in a 640px window and by 19px at 860px beside the docked sidebar. Even with the field at its minimum, Companies' actions did not fit a header under about 560px. CRM Sales Tasks lost 3px at 860px the same way.

## Fix

- `ViewCreateButton`, the shared New button, hides its "New" label in its header (non-sidebar) presentation once its `@container/split-header` content is 600px or narrower (a header under about 628px).
  - It keeps its plus icon, its menu caret, an accessible name (the caller's `aria-label`, else "New") and a tooltip.
  - Without a caret it becomes a 32px square. With one it narrows from about 93px to 54px.
  - This follows the existing rule for header actions. `EntityDetailTopBar` documents "header actions drop their labels first, at `@max-[600px]/split-header`", and `HeaderActionButton`, `DispatchAgentMenu` and `CallDetailView` drop their labels at that width. New stays visible.
- The list search browser suite's header fixture now uses the real `ViewCreateButton`. A new test checks that in a 550px header New drops its label, keeps its name and tooltip, and the open field fits whole; at 700px New keeps its label. The test fails without the change (19px overflow).
- `apps/web/AGENTS.md` and `docs/agent-guide/ui-conventions.md` describe the rule.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/list-search.tsx`

## Prior art

_not recorded_
