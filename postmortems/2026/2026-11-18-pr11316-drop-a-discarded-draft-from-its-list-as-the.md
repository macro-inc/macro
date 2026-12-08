---
pr: 11316
title: "fix(email): drop a discarded draft from its list as the discard starts"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.test.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.ts"
  - "apps/web/src/lib/queries/email/graphql/optimistic-thread.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): drop a discarded draft from its list as the discard starts

[#11316](https://github.com/macro-inc/macro/pull/11316), merged 2026-11-18.

## Symptom

After discarding a draft, its row could remain in Drafts until the server confirmed deletion.

## Root cause

The queued optimistic removal matched the client handle, while the cached thread held the saved draft under its server ID.

## Fix

Pass the cached draft into `executeGraphqlDeleteEmailDraft` and remove both IDs in `graphql/optimistic-thread.ts`. The optimistic thread then drops the draft on admission.

## How it was found

_not recorded_

## Prevention

`queries/email/draft-queue.test.ts` and `graphql/draft.test.ts` cover discarding a synced local draft whose IDs differ.

## Prior art

None found.
