---
pr: 9571
title: "fix(agent-reviews): keep review cards live without locking during saves"
date: 2026-11-04
area: "agent-reviews"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-reviews/primitives/review-controller.test.ts"
  - "apps/web/src/features/agent-reviews/primitives/review-controller.ts"
  - "apps/web/src/features/agent-reviews/views/persisted-review.test.tsx"
  - "apps/web/src/features/agent-reviews/views/persisted-review.tsx"
  - "apps/web/src/features/email-compose/browser-test/agent-review-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/agent-review.app.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/agent-review.html"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: written
---

# fix(agent-reviews): keep review cards live without locking during saves

[#9571](https://github.com/macro-inc/macro/pull/9571), merged 2026-11-04.

## Symptom

A review card could lock and lose focus or typed text while saving. The previous workaround made externally changed reviews stop updating.

## Root cause

A poll could observe the controller's own committed revision before the save settled, and the controller treated any newer revision as a conflicting edit.

## Fix

Restore the live review source in `persisted-review.tsx` and have `createReviewController` check for staleness only after saves and decisions settle. The intended suppression of initial composer saves did not land; the merged browser tests still waited for a normalization save on mount.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/agent-reviews/primitives/review-controller.test.ts`, `views/persisted-review.test.tsx`, and the email review browser case.

## Prior art

- [#9433](https://github.com/macro-inc/macro/pull/9433): It froze the rendered review to avoid the original edit lock.
