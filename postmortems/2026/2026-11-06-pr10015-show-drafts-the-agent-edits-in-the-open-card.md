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
source: enriched
---

# fix(agent-reviews): show drafts the agent edits in the open card

[#10015](https://github.com/macro-inc/macro/pull/10015), merged 2026-11-06.

## Symptom

An agent edit to an open review's draft could leave the card showing an old revision until reload.

## Root cause

The review controller adopted remote revisions only when drafts were unchanged, and mounted composers read the draft once.

## Fix

Adopt newer revisions when no local edits, writes, or errors are pending. Increment a generation when drafts differ and key the composer on it in `review-stack.tsx`.

## How it was found

The review update push and refetch delivered the newer revision, but the mounted card stayed stale.

## Prevention

Add revision adoption and remount cases in `review-controller.test.ts` and `review-stack.test.tsx`.

## Prior art

- [#9571](https://github.com/macro-inc/macro/pull/9571): Earlier review card update behavior during draft saves.
