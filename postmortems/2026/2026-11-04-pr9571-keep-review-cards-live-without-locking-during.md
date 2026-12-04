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
source: backfilled
---

# fix(agent-reviews): keep review cards live without locking during saves

[#9571](https://github.com/macro-inc/macro/pull/9571), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

A review poll that lands while an edit save is in flight returns the
revision that save already committed. The controller treated it as
someone else's change and locked the card: focus fell to the page, typed
text was lost, and `c` opened Create. #9433 hid this by passing the card
the first loaded record, which also stopped polled updates. Drafts edited
elsewhere never offered **Reload saved review**, and a review loaded
before it was presented stayed on "Preparing saved review…" with the
editor locked.

## Fix

- `PersistedReview` passes the live polled review to the email, calendar,
  and import cards again.
- `createReviewController` counts a newer revision as stale only once its
  own saves and decisions have settled.
- Opening a card no longer writes an edit. The email composer imported
  the agent's Markdown body into HTML and filled empty recipient fields,
  so its first emission never matched the saved draft. It now reports its
  serialized draft once loaded; the controller skips saves that match it
  while the saved draft is unchanged. Chat compares against the same form.
- New backend-free browser regression
  (`email-compose/browser-test/agent-review.app.e2e.ts`) mounts the real
  card over a routed review API: the poll-during-save race (focus kept,
  text kept, Create not pressed), status and draft changes from
  elsewhere, late presentation, and no save on an untouched open. Unit tests cover the controller race
  and live props.

MACRO-4554

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-reviews/primitives/review-controller.test.ts`
- `apps/web/src/features/agent-reviews/views/persisted-review.test.tsx`
- `apps/web/src/features/email-compose/browser-test/agent-review-fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/agent-review.app.e2e.ts`
- `apps/web/src/features/email-compose/browser-test/agent-review.html`

## Prior art

_not recorded_
