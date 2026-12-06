---
pr: 4528
title: "fix(email): show send button on mobile forward without typed body"
date: 2026-07-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): show send button on mobile forward without typed body

[#4528](https://github.com/macro-inc/macro/pull/4528), merged 2026-07-06.

## Symptom

The mobile thread composer hid Send when forwarding a message without adding typed text.

## Root cause

`BaseInput` checked `hasBodyText()` for mobile visibility even in forward mode, where the composer already carries quoted content.

## Fix

Exempt `effectiveReplyType() === 'forward'` from the mobile hide condition in `BaseInput.tsx`. Replies still require typed text for the button to appear.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
