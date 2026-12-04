---
pr: 3905
title: "fix(properties): menu style alignment, fix(md): reduce debounce time for rename mutation"
date: 2026-06-09
area: "properties"
crates: []
paths:
  - "js/app/packages/block-md/component/TitleEditor.tsx"
  - "js/app/packages/property/src/editors/selectors/PropertyEntitySelector.tsx"
severity: user-facing
source: enriched
---

# fix(properties): menu style alignment, fix(md): reduce debounce time for rename mutation

[#3905](https://github.com/macro-inc/macro/pull/3905), merged 2026-06-09.

## Symptom

Markdown title changes took two seconds to flush.

## Root cause

`TitleEditor` configured `debouncedFlushRename` with a 2,000 ms delay.

## Fix

`TitleEditor.tsx` reduces the delay to 400 ms. `PropertyEntitySelector.tsx` also makes the menu's non-shrinking item wrapper a flex container.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
