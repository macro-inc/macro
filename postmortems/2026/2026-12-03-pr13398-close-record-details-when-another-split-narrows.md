---
pr: 13398
title: "fix(crm): close record details when another split narrows the pane"
date: 2026-12-03
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/record-actions.browser.e2e.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): close record details when another split narrows the pane

[#13398](https://github.com/macro-inc/macro/pull/13398), merged 2026-12-03.

## Symptom

A company or person details panel could cover the record when another split narrowed the pane below 960 px.

## Root cause

`SidePanelLayoutInner` kept a `besideWhenWide` panel open when its presentation changed from beside the record to an overlay.

## Fix

`SidePanel.tsx` closes the panel when the pane becomes narrow and remembers whether it should reopen when width returns. A panel already closed in the wide layout stays closed.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/browser-test/archive/record-actions.browser.e2e.ts` covers the details panel through pane narrowing and widening.

## Prior art

None found.
