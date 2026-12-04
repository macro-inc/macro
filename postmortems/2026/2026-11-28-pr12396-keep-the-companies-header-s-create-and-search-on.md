---
pr: 12396
title: "fix(desktop): keep the Companies header's Create and Search on screen in a narrow window"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/people-display-menu.tsx"
  - "apps/web/src/features/crm/components/record-visibility-filter.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(desktop): keep the Companies header's Create and Search on screen in a narrow window

[#12396](https://github.com/macro-inc/macro/pull/12396), merged 2026-11-28.

## Symptom

In narrow desktop windows, the Companies header clipped its Create and Search actions.

## Root cause

The CRM header actions retained their width and did not progressively collapse like the Email and Tasks headers.

## Fix

Use `createLabelCollapse` in the CRM header to hide lower-priority controls as width decreases. Adapt `people-display-menu.tsx` to support collapsing the visibility label.

## How it was found

A native test measured both action buttons extending past the header boundary.

## Prevention

Add responsive behavior coverage in `apps/web/src/features/crm/views/crm-workspace.test.tsx` and the native browser runner.

## Prior art

None found.
