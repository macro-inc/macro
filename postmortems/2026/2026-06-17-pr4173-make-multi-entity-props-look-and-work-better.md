---
pr: 4173
title: "fix(side-panel): make multi-entity props look and work better"
date: 2026-06-17
area: "side-panel"
crates: []
paths:
  - "js/app/packages/app/component/side-panel/properties/EntityPropertiesSection.tsx"
severity: user-facing
source: enriched
---

# fix(side-panel): make multi-entity props look and work better

[#4173](https://github.com/macro-inc/macro/pull/4173), merged 2026-06-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In `EntityPropertiesSection.tsx`, put user-stack property triggers on an explicit surface layer. Update the rendering of multi-value property chips in `MultiValue`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
