---
pr: 3679
title: "fix(comments): pending send signal to disallow dupe comment send"
date: 2026-06-01
area: "comments"
crates: []
paths:
  - "js/app/packages/block-md/component/DiscussionInput.tsx"
  - "js/app/packages/channel/Input/SendAction.tsx"
  - "js/app/packages/core/comments/Comment.tsx"
  - "js/app/packages/core/comments/Inputs.tsx"
  - "js/app/packages/core/comments/Thread.tsx"
severity: user-facing
source: enriched
---

# fix(comments): pending send signal to disallow dupe comment send

[#3679](https://github.com/macro-inc/macro/pull/3679), merged 2026-06-01.

## Symptom

Sending a Markdown comment again while the first send was pending could post duplicates.

## Root cause

The submit handler in `js/app/packages/block-md/component/DiscussionInput.tsx` awaited `onSend` without tracking an in-flight submission.

## Fix

Set `isSending` before calling `onSend`, reject repeat submits, and disable the send action while it runs. Clear the flag in `finally`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
