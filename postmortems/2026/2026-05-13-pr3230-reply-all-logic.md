---
pr: 3230
title: "fix(email): Reply all logic"
date: 2026-05-13
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BottomReplyButtons.tsx"
  - "js/app/packages/block-email/component/MessageActions.tsx"
  - "js/app/packages/block-email/util/recipientConversion.ts"
severity: user-facing
source: backfilled
---

# fix(email): Reply all logic

[#3230](https://github.com/macro-inc/macro/pull/3230), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the Reply-all logic across the per-message top bar and the new bottom Reply/Forward buttons:

- **Predicate now accounts for the sender.** Previously Reply-all could appear when the only other party in `to`/`cc` was the sender (or yourself), making it functionally identical to Reply. New rule: hide Reply-all when you sent the message; otherwise show it only when ≥1 recipient remains in `to`+`cc` after filtering out *both* you and the sender. This matches `getReplyRecipientsFromParent` in `recipientConversion.ts`.
- **Bottom buttons** now render Reply (always) + Reply all (conditional) + Forward, left-aligned and indented to line up flush with the email body (Gmail-style).
- **Per-message top bar** now shows Reply alongside Reply all (rather than one-or-the-other), with tighter spacing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
