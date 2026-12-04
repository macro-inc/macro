---
pr: 9277
title: "fix(email): keep a closed phone reply composer closed after Save Draft"
date: 2026-10-31
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/primitives/thread-reply-area.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-reply-area.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep a closed phone reply composer closed after Save Draft

[#9277](https://github.com/macro-inc/macro/pull/9277), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

On phones, tapping Back → **Save Draft** in the full-screen email reply composer closed it, and then it opened again straight away. Users were stuck in that loop until they picked **Delete Draft**.

A thread whose last message has a reply draft opens the full-screen composer on touch devices. The effect that does this ran again on every change to the thread's messages or that draft. Saving changes the draft: the local working copy is rewritten, then the server acknowledges the save. So closing the composer with a draft that is still saving reopened it.

Task: MACRO-4495

## Fix

`createThreadReplyArea` now remembers whether the full-screen composer has been shown in the current thread. Once it has, a later draft change no longer reopens it. Switching threads resets the flag, so opening a thread with a draft still opens the composer, and so does a draft that first appears while the composer was never shown.

Desktop's inline reply is unchanged. Reply, the saved-draft row, and draft restoration open the composer explicitly, so they are unaffected.

Proof:
- A new unit test fails on `main` and passes here.
- A phone-sized browser run used the production thread view, mobile composer, and local draft storage, with the backend stubbed. It ran in Chromium and WebKit.
  - On `main`, Save Draft followed by the save's acknowledgement reopened the composer 3 times out of 3. That held both for an existing draft and for a new reply.
  - With this change, it reopened 0 times out of 3.
  - Here, the saved-draft row reopens the draft with its edits, and a reload opens it again as before.
  - Delete Draft closes the composer and discards the draft, on both `main` and this branch.

Reviewed with sol-loop: 1 round with GPT-6.1-Sol on xhigh. Sol verdict: approved

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/primitives/thread-reply-area.test.ts`

## Prior art

_not recorded_
