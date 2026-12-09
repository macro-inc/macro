---
pr: 6881
title: "fix(dictation): stop the mic sliding, polish the panel on touch"
date: 2026-09-24
area: "dictation"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/CollapsedInput.tsx"
  - "apps/web/src/components/ui/components/SendButton.tsx"
  - "apps/web/src/features/dictation/components/dictation-controls.tsx"
  - "apps/web/src/features/dictation/components/volume-timeline.tsx"
severity: user-facing
source: enriched
---

# fix(dictation): stop the mic sliding, polish the panel on touch

[#6881](https://github.com/macro-inc/macro/pull/6881), merged 2026-09-24.

## Symptom

The mic button shifted sideways when an empty mobile composer expanded.

## Root cause

The expanded composer made its Send button transparent but preserved its width, while `CollapsedInput.tsx` unmounted Send.

## Fix

`SendButton.tsx` removes hidden buttons from the layout, and `CollapsedInput` uses the same hidden setting. Dictation controls adopt the touch composer spacing and button fills, and the volume strip uses proportional bar heights.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6814](https://github.com/macro-inc/macro/pull/6814): Earlier dictation change cited as context for this follow-up.
- [#6816](https://github.com/macro-inc/macro/pull/6816): Earlier dictation change cited as context for this follow-up.
