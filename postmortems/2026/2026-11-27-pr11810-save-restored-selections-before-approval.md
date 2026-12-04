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
source: backfilled
---

# fix(reviews): save restored selections before approval

[#11810](https://github.com/macro-inc/macro/pull/11810), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

Restoring a review's original selections before an older edit finishes saving can leave that older edit queued. The card shows the restored selections, but approving imports the earlier excluded set.

## Fix

- Compare edits with the latest queued draft so restoring the saved value replaces an older queued or in-flight edit.
- Keep approval's existing save flush and acknowledged revision check. Add regressions for immediate approval and approval during an exclusion save.
- Document the immediate restore-and-approve check for desktop and mobile reviews.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-reviews/primitives/import-review.test.ts`

## Prior art

_not recorded_
