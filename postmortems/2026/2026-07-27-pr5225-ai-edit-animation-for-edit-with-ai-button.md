---
pr: 5225
title: "fix: ai edit animation for edit with ai button"
date: 2026-07-27
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DocumentAiEditBar.tsx"
severity: user-facing
source: enriched
---

# fix: ai edit animation for edit with ai button

[#5225](https://github.com/macro-inc/macro/pull/5225), merged 2026-07-27.

## Symptom

_not recorded_

## Root cause

`DocumentAiEditBar` provided an `onOps` callback that applied operations directly when
the editor and mapping were present.

## Fix

`apps/web/src/features/block-md/component/DocumentAiEditBar.tsx` removes that callback
and its `applyAiOps` import. The edit bar submits the request without its local
operation handler.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
