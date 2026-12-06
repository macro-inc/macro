---
pr: 1241
title: "fix(ai): soup input the semi-final-fixening"
date: 2026-01-29
area: "ai"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/utils/mentionsUtils.ts"
  - "js/app/packages/core/constant/featureFlags.ts"
severity: user-facing
source: enriched
---

# fix(ai): soup input the semi-final-fixening

[#1241](https://github.com/macro-inc/macro/pull/1241), merged 2026-01-29.

## Symptom

_not recorded_

## Root cause

`handleBasicMention` invoked the async snapshot handler without awaiting it. The snapshot decorator lacked a local Suspense boundary.

## Fix

Await `handleSnapshotMention` in `mentionsUtils.ts` and wrap the decorator in Suspense in `Snapshot.tsx`. Enable the unified-list AI input and reduce the single-line composer's right padding in `useChatInput.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
