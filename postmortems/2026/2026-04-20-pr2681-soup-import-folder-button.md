---
pr: 2681
title: "fix[soup]: import folder button"
date: 2026-04-20
area: "unknown"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
severity: user-facing
source: enriched
---

# fix[soup]: import folder button

[#2681](https://github.com/macro-inc/macro/pull/2681), merged 2026-04-20.

## Symptom

Soup's create menu had no folder import entry.

## Root cause

The create options in `soup-view-create-button.tsx` defined only a generic import entry that invoked the file picker in Documents.

## Fix

Add separate file and folder import entries in Documents and add folder import in Folders. Run the selected folder through `openFolderPicker`, `handleFolderSelect` and the existing upload handler.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
