---
pr: 4475
title: "fix(files): add Folder option to Files view create dropdown"
date: 2026-07-10
area: "files"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
severity: user-facing
source: enriched
---

# fix(files): add Folder option to Files view create dropdown

[#4475](https://github.com/macro-inc/macro/pull/4475), merged 2026-07-10.

## Symptom

The Files view's Create dropdown had no Folder option.

## Root cause

The `documents` entry in `VIEW_CREATE_BLOCKNAMES` omitted the `project` block type.

## Fix

`soup-view-create-button.tsx` includes `project` in the Files allowlist. The Folder
option uses the existing `runCreateAction` path.

## How it was found

A user reported that the Files Create dropdown did not offer folder creation.

## Prevention

No new regression test added.

## Prior art

None found.
