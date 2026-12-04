---
pr: 11810
title: "fix(reviews): save restored selections before approval"
date: 2026-11-27
area: "reviews"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agent-reviews/primitives/import-review.test.ts"
  - "apps/web/src/features/agent-reviews/primitives/review-controller.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(reviews): save restored selections before approval

[#11810](https://github.com/macro-inc/macro/pull/11810), merged 2026-11-27.

## Symptom

Restoring original import-review selections and approving quickly could import an older excluded set.

## Root cause

The review compared the restored selections with the saved value and could leave an older queued or in-flight edit as the latest draft.

## Fix

The review compares against the latest queued draft, so restoring the original choices supersedes the older edit. Approval still flushes the save and checks its acknowledged revision.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agent-reviews/primitives/import-review.test.ts` covers immediate approval and approval during an exclusion save.

## Prior art

None found.
