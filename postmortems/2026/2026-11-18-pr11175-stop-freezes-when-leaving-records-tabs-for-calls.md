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
source: enriched
---

# fix(crm): stop freezes when leaving records tabs for Calls

[#11175](https://github.com/macro-inc/macro/pull/11175), merged 2026-11-18.

## Symptom

Opening Calls from a CRM records tab could leave the old screen visible with navigation stuck.

## Root cause

`SplitPanel` used a layout mirror that could lag the committed route. Calls mounted without its required collection provider.

## Fix

`SplitPanel.tsx` resolves collection ownership from the committed pane route via the component registry before rendering the outlet. The provider follows the destination on reuse or history restoration.

## How it was found

_not recorded_

## Prevention

`SplitPanel-collection-navigation.test.tsx` covers CRM-to-Calls navigation, history, and reuse without a layout remount.

## Prior art

None found.
