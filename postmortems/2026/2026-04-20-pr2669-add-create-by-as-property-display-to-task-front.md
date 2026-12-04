---
pr: 2669
title: "fix(task): add create by as property display to task front-matter"
date: 2026-04-20
area: "task"
crates: []
paths:
  - "js/app/packages/block-md/component/FrontMatterProperties.tsx"
  - "js/app/packages/core/component/Properties/component/panel/PropertyGrid.tsx"
severity: user-facing
source: enriched
---

# fix(task): add create by as property display to task front-matter

[#2669](https://github.com/macro-inc/macro/pull/2669), merged 2026-04-20.

## Symptom

Task front matter did not display a Created By property.

## Root cause

The front matter renderer drew property rows from its property set and did not synthesize one from document ownership metadata.

## Fix

In `js/app/packages/block-md/component/FrontMatterProperties.tsx`, read document metadata and build a display property from its owner for tasks. Include it in the displayed task properties when an owner is available.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
