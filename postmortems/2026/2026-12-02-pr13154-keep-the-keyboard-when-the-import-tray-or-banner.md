---
pr: 13154
title: "fix(import): keep the keyboard when the import tray or banner closes"
date: 2026-12-02
area: "import"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/import-jobs/browser-test/tray.browser.e2e.ts"
  - "apps/web/src/features/import-jobs/components/import-jobs-tray.test.tsx"
  - "apps/web/src/features/import-jobs/components/import-jobs-tray.tsx"
  - "apps/web/src/features/system-status/components/StatusBanner.test.tsx"
  - "apps/web/src/features/system-status/components/StatusBanner.tsx"
severity: user-facing
source: backfilled
---

# fix(import): keep the keyboard when the import tray or banner closes

[#13154](https://github.com/macro-inc/macro/pull/13154), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Closing an import tray row or the system status banner with the mouse moved focus onto the close button, which then unmounted, so focus fell to the page and the view's keyboard shortcuts stopped answering until the next click. Both buttons now cancel their mousedown, as a notice's close button already does, so the keyboard stays where it was; Tab then Enter or Space still closes them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/import-jobs/browser-test/tray.browser.e2e.ts`
- `apps/web/src/features/import-jobs/components/import-jobs-tray.test.tsx`
- `apps/web/src/features/system-status/components/StatusBanner.test.tsx`

## Prior art

_not recorded_
