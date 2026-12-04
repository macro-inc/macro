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
source: backfilled
---

# fix(properties): show a picked entity's name instead of "Loading…"

[#9195](https://github.com/macro-inc/macro/pull/9195), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

Picking a different project in a task's Project chip showed the pick within a frame, but the chip read "Loading…" for a frame or two before the name. The new value mounts a fresh `InitiativeIdentity` observer, and a new observer is pending until the cache worker answers, even when the cache already holds the project. On a task with no project, the first save also gives the placeholder property its real ID. The title row keyed its chips by property ID, so it remounted the chip, dropped the pick, and showed "Loading…" a second time.

## Fix

The entity picker already has the name it listed, so it passes it along with the save, from the popover and the touch picker sheet alike:

```
picker click ─► EntityEditor: onSave(property, values, pickedNames)
             ─► Property.Root pending { value, entityNames }
             ─► Property.Text: own read pending ? picked name : the read's name
```

- `Property.Root` keeps the last pick's names for its property until the next pick, or until that save fails, and exposes them as `pickedEntityName(id)`. They outlive the pending value because the chip's own read can answer after the source shows the pick. Chips use them only while that read loads. Consumers' save handlers keep their two-argument signature.
- `usePropertyEntityDisplay` takes a `loadingName` to show instead of "Loading…" while its own read loads. The authorized read still decides the final label, including "Project unavailable".
- The task title row keys its chips by definition ID, so the save that assigns a placeholder its ID keeps the same Root and its pick.

Measured on dev with development builds of `main` and this branch, 4 picks between two projects on the same task: `main` showed "Loading…" at +3–5 ms and the name at +6–16 ms. This branch showed the name at +3–4 ms and never "Loading…", including the first pick on a task with no project.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`
- `apps/web/src/features/property/component/ProjectLinkPill.test.tsx`
- `apps/web/src/features/property/core/Root.test.tsx`
- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`
- `apps/web/src/features/property/editors/popover/SelectEditor.test.tsx`
- `apps/web/src/features/property/extractors/PropertyPill.test.tsx`
- `apps/web/src/features/property/hooks/usePropertyEntityDisplay.test.tsx`

## Prior art

_not recorded_
