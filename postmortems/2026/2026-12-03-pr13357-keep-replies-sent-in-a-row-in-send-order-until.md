---
pr: 13357
title: "fix(email): keep replies sent in a row in send order until they're sent"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.test.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.test.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep replies sent in a row in send order until they're sent

[#13357](https://github.com/macro-inc/macro/pull/13357), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Two replies sent a few seconds apart in an open thread showed in the wrong order until both were delivered. A reply's place in the thread came from its dates, and those changed as the reply went out:

- The sending device's copy sorted at the time it first showed.
- The server's copy sorted at the time the server accepted it.
- The delivered copy sorted at its delivery time: the end of the undo window plus about a second.

So a reply sent within the undo window of the one before it sorted above that one, from the earlier reply's delivery until its own. Mail that arrived during a reply's undo window jumped the same way: it showed below the reply, then above it once the reply was delivered.

## Fix

A send still in its undo window now sorts at the time it goes out. Every thread read already carries that time. While a send is accepted but not yet delivered, the server returns its scheduled send time, which is the end of the undo window. Delivery then moves the message by about a second.

```
reply 1 sent at 0 s, reply 2 at 5 s; 10 s undo window, delivery about 1 s later

                         before                     after
0-5 s                    r1 a teammate                      r1 a teammate
5-11 s                   r1 @0.3, r2 a teammate             r1 a teammate, r2 a teammate
11-16 s (r1 delivered)   r2 a teammate, r1 a teammate  (wrong)     r1 a teammate, r2 a teammate
after 16 s               r1 a teammate, r2 a teammate             r1 a teammate, r2 a teammate
```

The sending device shows its own copy before any thread read does. That copy now takes the send time the server answered the send with. Until the server answers, it sorts just after everything the thread shows and every send accepted before it, because it will go out after all of them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/core/thread-messages.test.ts`
- `apps/web/src/features/email-thread/primitives/optimistic-send.test.ts`

## Prior art

_not recorded_
