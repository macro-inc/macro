---
pr: 319
title: "fix: entity data click on project icon go to not working"
date: 2025-11-24
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix: entity data click on project icon go to not working

[#319](https://github.com/macro-inc/macro/pull/319), merged 2025-11-24.

## Symptom

Clicking a project icon in the entity list could open the item instead of its project.

## Root cause

The click handler in `EntityWithEverything.tsx` gated its `closest` lookup on `HTMLElement`. SVG click targets implement `Element` but do not pass the narrower check.

## Fix

`EntityWithEverything.tsx` checks for `Element` before looking up the target's ancestor. This lets clicks on the SVG icon follow the project-navigation path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
