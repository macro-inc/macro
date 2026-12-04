---
pr: 7598
title: "fix(files): upload dropped files into the open folder"
date: 2026-10-06
area: "files"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-project/component/Block.test.tsx"
  - "apps/web/src/features/block-project/component/Block.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(files): upload dropped files into the open folder

[#7598](https://github.com/macro-inc/macro/pull/7598), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Dropping files from the computer into an open folder uploaded them outside that folder because the nested file list handled the drop without receiving the folder ID. Pass the open folder ID to the list's upload handler so dropped files retain their destination.

Adds regression coverage for single-file and multiple-file drops and updates the browser verification guide.

Validation:
- Both regression tests fail without the fix and pass with it.
- `bun run test --project app src/features/block-project/component/Block.test.tsx` — 2 passed.
- `just check` and `git diff --check` passed.
- Browser verification remains incomplete: the shared browser connection repeatedly timed out.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-project/component/Block.test.tsx`

## Prior art

_not recorded_
