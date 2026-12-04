---
pr: 9201
title: "fix(projects): collapse section tabs to icons in narrow splits"
date: 2026-10-30
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/components/entity-detail/EntityDetailTopBar.tsx"
  - "apps/web/src/features/crm/browser-test/mobile-insets.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/lib/i18n/locales/en/tabs.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(projects): collapse section tabs to icons in narrow splits

[#9201](https://github.com/macro-inc/macro/pull/9201), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In a narrow split or on a phone, the project header's Overview and Tasks tabs shrank inside a scrolling wrapper, so Tasks was clipped under Share and the project name was squeezed. `EntityDetailTopBar` now measures itself, and below 600px the tabs collapse to `Tabs iconOnly` with tooltips, the same pattern as CRM record tabs, and stop shrinking so the breadcrumb truncates instead. It measures the bar rather than the split panel because the Tasks sidebar can take part of the panel's width, and the 600px cutoff sits just under where header actions drop their labels, so the header narrows in stages.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/mobile-insets.tsx`

## Prior art

_not recorded_
