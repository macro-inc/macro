---
pr: 3248
title: "fix(email): add @mention'd users to CC in reply and compose"
date: 2026-05-13
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/ComposeBody.tsx"
  - "js/app/packages/block-email/util/mentionToCc.ts"
  - "js/app/packages/core/component/LexicalMarkdown/utils/mentionsUtils.ts"
severity: user-facing
source: enriched
---

# fix(email): add @mention'd users to CC in reply and compose

[#3248](https://github.com/macro-inc/macro/pull/3248), merged 2026-05-13.

## Symptom

Mentioning a person in an email reply or a new email did not add a usable CC recipient.

## Root cause

`BaseInput` split a bare user ID as though it contained an email. `ComposeBody` lacked the mention callback, and `handleUserMention` gated the callback on a block ID that the compose split did not have.

## Fix

`mentionsUtils.ts` carries the email in `UserMentionRecord` and runs the callback outside the block ID gate. `BaseInput.tsx` and `ComposeBody.tsx` use `addUserMentionToCc` to add the recipient while avoiding duplicates in To and CC.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
