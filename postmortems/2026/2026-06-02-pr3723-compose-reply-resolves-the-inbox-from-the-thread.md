---
pr: 3723
title: "fix(email): compose/reply resolves the inbox from the thread, not links[0]"
date: 2026-06-02
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-email/component/createEmailFormState.ts"
severity: user-facing
source: backfilled
---

# fix(email): compose/reply resolves the inbox from the thread, not links[0]

[#3723](https://github.com/macro-inc/macro/pull/3723), merged 2026-06-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Reply/compose was inbox-unaware: it computed reply recipients against the account email (so replying within a secondary inbox the account itself sent from was misread as "I sent this" and addressed the original recipient instead of the sender), and resolved the "from" inbox as `links[0]` instead of the thread's inbox. Resolve both from the thread/draft `link_id`, falling back to the primary inbox. Frontend-only; implements task 019e89fe.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
