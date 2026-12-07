---
pr: 9266
title: "fix(properties): keep side panel focus when a first value saves"
date: 2026-11-02
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
severity: user-facing
source: enriched
---

# fix(properties): keep side panel focus when a first value saves

[#9266](https://github.com/macro-inc/macro/pull/9266), merged 2026-11-02.

## Symptom

Selecting the first value for an empty side-panel property could drop keyboard focus to the page body or send it to the title row.

## Root cause

`EntityPropertiesSection.tsx` recreated rows as a placeholder became an optimistic and then saved assignment. `Property.Root` searched the whole document for a replacement trigger.

## Fix

The panel keys rows by property definition ID, preserving the element across assignment changes. `Root.tsx` scopes fallback focus lookup to its own component.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/core/Root.test.tsx` and `apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.test.tsx` cover focus with duplicate controls and first assignment.

## Prior art

- [#9195](https://github.com/macro-inc/macro/pull/9195): keyed the task title's copy of a property by stable definition ID.
