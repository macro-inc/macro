---
pr: 10015
title: "fix(agent-reviews): show drafts the agent edits in the open card"
date: 2026-11-06
area: "agent-reviews"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-reviews/primitives/review-controller.test.ts"
  - "apps/web/src/features/agent-reviews/primitives/review-controller.ts"
  - "apps/web/src/features/agent-reviews/views/review-stack.test.tsx"
  - "apps/web/src/features/agent-reviews/views/review-stack.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agent-reviews): show drafts the agent edits in the open card

[#10015](https://github.com/macro-inc/macro/pull/10015), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

After an agent edited a draft in an open review (for example changing only an email's subject through DecideReview), the review card in the session kept showing the old draft until a page reload. The `_macro/review_updated` push arrived and the card refetched the newer revision, but the review controller adopted a newer revision only when its drafts were unchanged, and the composers read their draft once at mount. The card stayed on the old subject, locked as stale.

## Fix

- `createReviewController` adopts any newer revision while there are no unsaved local edits, writes in flight, or errors. When the adopted drafts differ from the mounted ones it bumps a `generation`, which reload also bumps.
- `ReviewStack` keys its composer on that generation, so the composer remounts with the saved draft.
- With unsaved local edits the card still keeps them and offers **Reload saved review**, as before.
- `docs/agent-guide/ai-chat.md` describes drafts set by the agent appearing in place.

Decision: the email composer reports edits 150 ms after typing settles. A revision that lands inside that window remounts the composer and drops those last keystrokes. The window is small, and holding the card stale instead would bring back this bug, so the race is accepted.

MACRO-4945

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-reviews/primitives/review-controller.test.ts`
- `apps/web/src/features/agent-reviews/views/review-stack.test.tsx`

## Prior art

_not recorded_
