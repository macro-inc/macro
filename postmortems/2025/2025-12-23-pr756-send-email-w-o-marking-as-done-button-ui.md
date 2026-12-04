---
pr: 756
title: "fix(email): Send email w/o marking as done & button UI"
date: 2025-12-23
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): Send email w/o marking as done & button UI

[#756](https://github.com/macro-inc/macro/pull/756), merged 2025-12-23.

## Symptom

Sending a reply from the email thread's primary button or standard send shortcut marked
the thread done.

## Root cause

`BaseInput` wired the primary send button to `sendEmail(true)` and registered the
standard shortcut for send-and-mark-done.

## Fix

`js/app/packages/block-email/component/BaseInput.tsx` replaces the split button with a
single arrow button that calls `sendEmail()`. Command+Enter now sends the reply, and
Shift+Command+Enter sends and marks the thread done.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
