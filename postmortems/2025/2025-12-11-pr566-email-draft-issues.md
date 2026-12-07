---
pr: 566
title: "fix: email draft issues"
date: 2025-12-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/signal/emailDraft.ts"
  - "js/app/packages/block-email/util/getHeaderValue.spec.ts"
  - "js/app/packages/block-email/util/getHeaderValue.ts"
severity: user-facing
source: enriched
---

# fix: email draft issues

[#566](https://github.com/macro-inc/macro/pull/566), merged 2025-12-11.

## Symptom

Saved replies could be missing when the email composer opened before thread data had loaded. Clearing a draft's content also left its saved draft behind.

## Root cause

`Email.tsx` built the reply draft map from a one-time `untrack(threadData)` read. In `BaseInput.tsx`, collecting no draft returned an error without deleting a previously saved draft.

## Fix

Populate the map when `threadQuery` settles, using `replying_to_id`, and gate reply rendering on `draftsSettled`. In `BaseInput.tsx`, delete a saved draft when its contents become empty and await draft deletion and reset after a successful send.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
