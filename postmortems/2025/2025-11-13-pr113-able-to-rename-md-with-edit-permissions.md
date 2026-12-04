---
pr: 113
title: "fix: able to rename md with edit permissions"
date: 2025-11-13
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/TitleEditor.tsx"
severity: user-facing
source: enriched
---

# fix: able to rename md with edit permissions

[#113](https://github.com/macro-inc/macro/pull/113), merged 2025-11-13.

## Symptom

Users with edit access could not rename a Markdown document they did not own.

## Root cause

In `block-md/component/TitleEditor.tsx`, `TitleEditor` used `useIsDocumentOwner` to decide whether the title was editable.

## Fix

Use `useCanEdit` for the title's `contentEditable` state. Apply the same permission to the text-selection class so both behaviors agree.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
