---
pr: 3439
title: "fix(soup): task narrow view"
date: 2026-05-22
area: "soup"
crates: []
paths:
  - "js/app/.gitignore"
  - "js/app/packages/entity/src/composed/list-entity/narrow-layout.tsx"
  - "js/app/packages/entity/src/extractors-property/entity-key-properties.tsx"
severity: user-facing
source: enriched
---

# fix(soup): task narrow view

[#3439](https://github.com/macro-inc/macro/pull/3439), merged 2026-05-22.

## Symptom

The narrow task row showed individual assignee avatars and property-edit carets in limited space.

## Root cause

`NarrowLayout` used common property rendering defaults, with two visible assignee avatars and a caret.

## Fix

`narrow-layout.tsx` passes `maxUserStackUsers={0}` and `showCaret={false}`. `entity-key-properties.tsx` forwards both options to the property row and adjusts narrow empty-state rendering.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
