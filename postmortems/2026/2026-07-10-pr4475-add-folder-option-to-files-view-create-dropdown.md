---
pr: 4475
title: "fix(files): add Folder option to Files view create dropdown"
date: 2026-07-10
area: "files"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
severity: user-facing
source: backfilled
---

# fix(files): add Folder option to Files view create dropdown

[#4475](https://github.com/macro-inc/macro/pull/4475), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

Reported by Evan in #bug-reports (2026-07-02): *"no option to create a folder in `Files` create dropdown."*

Folder creation already exists everywhere else — the global launcher (`CREATABLE_BLOCKS` has a Folder entry), the in-folder `ProjectCreateMenu`, and the Files empty state all offer it — so this was just an omission from this one view's allowlist. The option reuses the existing `runCreateAction('project')` plumbing and `EntityIcon` lookup; no new code paths.

## Fix

Adds a **Folder** entry to the Files view's create dropdown by including `'project'` in the `documents` allowlist in `VIEW_CREATE_BLOCKNAMES` (`soup-view-create-button.tsx`).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
