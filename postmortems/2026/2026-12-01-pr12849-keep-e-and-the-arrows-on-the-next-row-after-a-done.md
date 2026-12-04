---
pr: 12849
title: "fix(notifications): keep e and the arrows on the next row after a done"
date: 2026-12-01
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/browser-test/keyboard-done.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep e and the arrows on the next row after a done

[#12849](https://github.com/macro-inc/macro/pull/12849), merged 2026-12-01.

## Symptom

After marking a notification Done with `e`, pressing it again could do nothing and Down could start at the top.

## Root cause

In `notifications-view.tsx`, the preview moved to the next item but keyboard focus still referenced the removed row. A pending preview update could also lag the action.

## Fix

Move list focus to the next row or remaining stack item when applying Done. Settle pending preview navigation before removing the row.

## How it was found

_not recorded_

## Prevention

Add repeated Done and arrow navigation coverage in `features/notifications-inbox/browser-test/keyboard-done.browser.e2e.ts`.

## Prior art

None found.
