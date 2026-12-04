---
pr: 12092
title: "fix(property): stop the entity picker from freezing on long lists"
date: 2026-11-26
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/selector-pagination.browser.e2e.ts"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/browser-test/entity-list.ts"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntityRow.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.long-list.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/routines/components/routine-knob-entity.long-list.test.tsx"
  - "apps/web/src/features/routines/components/routine-knob-entity.test.tsx"
  - "apps/web/src/features/routines/components/routine-knob-entity.tsx"
severity: user-facing
source: enriched
---

# fix(property): stop the entity picker from freezing on long lists

[#12092](https://github.com/macro-inc/macro/pull/12092), merged 2026-11-26.

## Symptom

Opening a routine's entity picker with thousands of channels could freeze the app, and updates could freeze it again.

## Root cause

`PropertyEntitySelector` mounted every loaded row and rebuilt them when the list changed. Each channel row could trigger a picture lookup.

## Fix

The picker virtualizes the list and moves visible-row rendering into `PropertyEntityRow`. The routine entity knob also virtualizes its database rows.

## How it was found

A production-like run reproduced excessive mounted rows with 5,400 channels.

## Prevention

`apps/web/src/features/property/editors/selectors/PropertyEntitySelector.long-list.test.tsx` and `apps/web/src/features/routines/components/routine-knob-entity.long-list.test.tsx` cover large lists.

## Prior art

None found.
