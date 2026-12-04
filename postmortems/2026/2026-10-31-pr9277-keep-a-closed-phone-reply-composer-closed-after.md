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
source: enriched
---

# fix(email): keep a closed phone reply composer closed after Save Draft

[#9277](https://github.com/macro-inc/macro/pull/9277), merged 2026-10-31.

## Symptom

On phones, Back followed by Save Draft closed the full-screen email reply composer and immediately reopened it.

## Root cause

The effect in `createThreadReplyArea` reopened the composer whenever it saw a draft on the last message. Saving the draft retriggered that effect.

## Fix

`thread-reply-area.ts` tracks whether the composer has been displayed for the current thread. Later draft updates leave it closed, and a thread change resets the flag.

## How it was found

_not recorded_

## Prevention

`thread-reply-area.test.ts` verifies that a closed touch composer stays closed when its saved draft updates.

## Prior art

None found.
