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
source: enriched
---

# fix(import): keep the keyboard when the import tray or banner closes

[#13154](https://github.com/macro-inc/macro/pull/13154), merged 2026-12-02.

## Symptom

Dismissing an import tray row or system status banner with the mouse could leave view shortcuts inactive until another click.

## Root cause

The mouse press moved focus to the close button, and dismissing the row or banner unmounted that focused element.

## Fix

`import-jobs-tray.tsx` and `StatusBanner.tsx` prevent the default focus move on mousedown. Click and keyboard activation still dismiss the notification.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/import-jobs/browser-test/tray.browser.e2e.ts`, `components/import-jobs-tray.test.tsx`, and `apps/web/src/features/system-status/components/StatusBanner.test.tsx` cover dismissal and focus.

## Prior art

None found.
