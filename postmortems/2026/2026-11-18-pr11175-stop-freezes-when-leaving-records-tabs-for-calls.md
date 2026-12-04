---
pr: 11175
title: "fix(crm): stop freezes when leaving records tabs for Calls"
date: 2026-11-18
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/README.md"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-collection-navigation.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(crm): stop freezes when leaving records tabs for Calls

[#11175](https://github.com/macro-inc/macro/pull/11175), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Opening Calls from a CRM records tab can leave the previous screen visible and navigation unusable. Calls renders before the layout mirror updates and misses its required collection provider.

[Task](https://macro.com/app/task/01a1ebf3-143f-7753-b72d-9f2429456c1e)

## Fix

- Resolve collection-provider ownership from the committed pane route before mounting its outlet.
- Cover CRM-to-Calls navigation, history restoration, and split reuse with a regression that preserves the previous layout mount.
- Document the provider boundary and desktop and phone navigation checks.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/SplitPanel-collection-navigation.test.tsx`
- `apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx`
- `apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx`

## Prior art

_not recorded_
