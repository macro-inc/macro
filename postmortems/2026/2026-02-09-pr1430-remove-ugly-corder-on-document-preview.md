---
pr: 1430
title: "fix(core): remove ugly corder on document preview"
date: 2026-02-09
area: "core"
crates: []
paths:
  - "js/app/packages/core/component/DocumentPreview.tsx"
severity: user-facing
source: enriched
---

# fix(core): remove ugly corder on document preview

[#1430](https://github.com/macro-inc/macro/pull/1430), merged 2026-02-09.

## Symptom

The popup document preview displayed an unwanted background at its corner.

## Root cause

`PopupPreview` in `js/app/packages/core/component/DocumentPreview.tsx` applied `bg-dialog` to the outer wrapper.

## Fix

The wrapper drops `bg-dialog`. It keeps its width, clipping, and text styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1141](https://github.com/macro-inc/macro/pull/1141): Earlier fix for a document preview corner artifact.
