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
source: enriched
---

# fix(email): keep replies sent in a row in send order until they're sent

[#13357](https://github.com/macro-inc/macro/pull/13357), merged 2026-12-03.

## Symptom

Two email replies sent seconds apart could appear out of order until delivery. Incoming mail could also shift position during a reply's undo window.

## Root cause

Local, accepted, and delivered versions of a message sorted by different timestamps, so delivery could reorder successive sends.

## Fix

Use scheduled send time for accepted messages in `thread-messages.ts`. Keep pending local sends at the end in `optimistic-send.ts` until server timing is known.

## How it was found

_not recorded_

## Prevention

`email-thread/core/thread-messages.test.ts` and `primitives/optimistic-send.test.ts` cover order across the local, accepted, and delivered states.

## Prior art

None found.
