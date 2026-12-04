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
source: backfilled
---

# fix(property): stop the entity picker from freezing on long lists

[#12092](https://github.com/macro-inc/macro/pull/12092), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Opening a routine's entity knob froze the app for accounts with a lot of data, and kept freezing it while the picker stayed open.

The knob opens the properties' entity picker. Kinds without an explicit pool (channels, say) list everything the account has, since the picker's caps were removed to show every loaded page, and every listed row was mounted. Each channel row looks up its channel's picture, 50 per request, and any change to the list, such as a message in any channel, rebuilt every row.

Measured with 5,400 channels on a production-type bundle, desktop width:

| | before | after |
| --- | --- | --- |
| rows mounted while opening | 15,800 | 55 |
| main thread blocked while opening | 9.4 s | no long task |
| picture requests | 88 | 1 |
| per message posted while open | every row rebuilt, 2.7 to 3.2 s blocked | 11 rows, no long task |

A database knob has a list of its own, which mounted every database too (1.2 s for 2,000).

## Fix

- `PropertyEntitySelector` virtualizes its list with `virtua`, so only the rows in view are mounted and look up pictures. Every picker built on it gets this, property popovers included. Paging, ordering and the rows listed are unchanged.
- The row moves to `PropertyEntityRow`. It keeps pointer events while the list scrolls, so a click right after a scroll still picks, and scrolls itself into view when keys highlight it.
- The database knob's list virtualizes too. It keeps mounted the radios that arrow keys reach: the picked one's neighbors and both ends. On desktop it now scrolls at the same height as the other kinds' lists.
- Browser tests that read rows further down the picker use `property/browser-test/entity-list.ts` to scroll to them.

Reviewed took 3 rounds with gpt-6.2-sol. Verdict: approved.

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/archive/selector-pagination.browser.e2e.ts`
- `apps/web/src/features/property/browser-test/entity-list.ts`
- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`
- `apps/web/src/features/property/editors/selectors/PropertyEntitySelector.long-list.test.tsx`
- `apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx`
- `apps/web/src/features/routines/components/routine-knob-entity.long-list.test.tsx`
- `apps/web/src/features/routines/components/routine-knob-entity.test.tsx`

## Prior art

_not recorded_
