---
pr: 4292
title: "fix(github): use senderGithubLogin as backup for github notifications"
date: 2026-06-23
area: "github"
crates: []
paths:
  - "js/app/packages/entity/src/composed/list-entity/task.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-description-helpers.ts"
  - "js/app/packages/entity/src/extractors-notification/notification-description.tsx"
  - "js/app/packages/entity/tests/notification-description.test.ts"
severity: user-facing
source: enriched
---

# fix(github): use senderGithubLogin as backup for github notifications

[#4292](https://github.com/macro-inc/macro/pull/4292), merged 2026-06-23.

## Symptom

A pull request notification could omit the actor's name, including in task rows, when the sender had no app user ID.

## Root cause

The renderers relied on `sender_id` and skipped the account login available in notification metadata.

## Fix

`notification-description-helpers.ts` extracts the login and deduplicates logins for a notification stack. `notification-description.tsx` and `task.tsx` display that fallback when the app sender ID is unavailable.

## How it was found

_not recorded_

## Prevention

`js/app/packages/entity/tests/notification-description.test.ts` adds coverage for extracting and deduplicating sender logins.

## Prior art

None found.
