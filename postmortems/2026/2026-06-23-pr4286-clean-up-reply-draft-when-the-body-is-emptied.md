---
pr: 4286
title: "fix(email): clean up reply draft when the body is emptied"
date: 2026-06-23
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
  - "js/app/packages/queries/email/draft.ts"
severity: user-facing
source: enriched
---

# fix(email): clean up reply draft when the body is emptied

[#4286](https://github.com/macro-inc/macro/pull/4286), merged 2026-06-23.

## Symptom

Clearing a reply body could leave an empty draft behind and keep its thread in Drafts.

## Root cause

The reply `collectDraft` passed auto-derived recipients to `hasDraftContent`, keeping the blank draft alive. The delete mutation invalidated the draft ID, leaving the Soup thread entry stale.

## Fix

Omit recipient count from the reply content check while retaining it for compose. Pass the thread ID to `useDeleteDraftMutation` and refetch the email thread after deletion.

## How it was found

The PR body records an in-app check that typing created a draft and clearing the reply body removed it.

## Prevention

No new regression test added.

## Prior art

- [#1973](https://github.com/macro-inc/macro/pull/1973): Earlier change to prevent saving blank email drafts.
