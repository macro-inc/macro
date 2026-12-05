---
pr: 4319
title: "fix(md): scoped select-none on static code box accessory"
date: 2026-06-24
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/accessory/CodeBoxAccessory.tsx"
severity: user-facing
source: enriched
---

# fix(md): scoped select-none on static code box accessory

[#4319](https://github.com/macro-inc/macro/pull/4319), merged 2026-06-24.

## Symptom

Selecting text near a static code box could include its language label.

## Root cause

`StaticLabel` in `CodeBoxAccessory.tsx` rendered the language name in a selectable span.

## Fix

`StaticLabel` adds `select-none` to the language label span. The selection rule is scoped to the label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
