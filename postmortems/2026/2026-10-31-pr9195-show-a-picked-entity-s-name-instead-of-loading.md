---
pr: 9195
title: "fix(properties): show a picked entity's name instead of \"Loading\u2026\""
date: 2026-10-31
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/ProjectLinkPill.test.tsx"
  - "apps/web/src/features/property/component/ProjectLinkPill.tsx"
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/core/context.ts"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/editors/popover/SelectEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/extractors/PropertyPill.test.tsx"
  - "apps/web/src/features/property/extractors/PropertyText.tsx"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.test.tsx"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.tsx"
severity: user-facing
source: enriched
---

# fix(properties): show a picked entity's name instead of "Loading…"

[#9195](https://github.com/macro-inc/macro/pull/9195), merged 2026-10-31.

## Symptom

A task's Project chip briefly displayed Loading after a pick, including the first pick on an unassigned task.

## Root cause

A newly mounted entity observer waited for the cache response. Keying the title chip by property ID also remounted it when the first save assigned that ID.

## Fix

The entity picker passes the display name into `Property.Root`. `ProjectLinkPill` and `usePropertyEntityDisplay` show that name while the authorized read is pending, and the task title row keys the chip by definition ID.

## How it was found

The PR measured Loading appearing within milliseconds of project picks across repeated trials.

## Prevention

No new regression test added.

## Prior art

- [#9124](https://github.com/macro-inc/macro/pull/9124): Earlier fix showing the picked value before its save completes.
- [#9119](https://github.com/macro-inc/macro/pull/9119): Earlier change preserving property chip identity across refetches.
