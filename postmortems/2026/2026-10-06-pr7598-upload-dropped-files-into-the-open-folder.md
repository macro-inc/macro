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
source: enriched
---

# fix(files): upload dropped files into the open folder

[#7598](https://github.com/macro-inc/macro/pull/7598), merged 2026-10-06.

## Symptom

Files dropped into an open folder uploaded outside that folder.

## Root cause

`ProjectEntityListContent` did not pass its project ID to the nested upload target.

## Fix

Pass the open folder as `uploadProjectId` to `SoupViewList` in `Block.tsx`. The nested drop handler can now use that folder destination.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-project/component/Block.test.tsx` covers single and multiple file drops.

## Prior art

None found.
