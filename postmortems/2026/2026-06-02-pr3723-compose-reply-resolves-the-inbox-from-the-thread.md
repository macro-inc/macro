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
source: enriched
---

# fix(email): compose/reply resolves the inbox from the thread, not links[0]

[#3723](https://github.com/macro-inc/macro/pull/3723), merged 2026-06-02.

## Symptom

Replying from a secondary inbox could choose the original recipient instead of the sender. The composer could also pick the wrong From inbox.

## Root cause

Reply recipients in `createEmailFormState.ts` were calculated against the account email. Standalone compose and fallback logic selected the first link in the response.

## Fix

Resolve the mailbox from the thread or draft `link_id` in `BaseInput.tsx`, `compose/Compose.tsx`, and `createEmailFormState.ts`. Use its email for reply and From details, with the primary inbox as the composer fallback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
