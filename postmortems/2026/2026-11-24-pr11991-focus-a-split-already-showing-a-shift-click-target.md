---
pr: 11991
title: "fix(split-layout): focus a split already showing a Shift-click target"
date: 2026-11-24
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/claimed-replace.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(split-layout): focus a split already showing a Shift-click target

[#11991](https://github.com/macro-inc/macro/pull/11991), merged 2026-11-24.

## Symptom

Shift-click did nothing when another split already showed a target as a hosted detail, such as a company under Customers.

## Root cause

`findOpenView` could not see the hosted detail. The router sent the open to its existing claiming pane, but `createNewSplit` did not activate it.

## Fix

Track existing split IDs in `layoutManager.ts`. After a committed navigation, activate the existing split when the router sends the open to it.

## How it was found

_not recorded_

## Prevention

`split-layout/tests/claimed-replace.test.ts` verifies that opening an already claimed hosted project brings its split forward.

## Prior art

None found.
