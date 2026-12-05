---
pr: 9623
title: "fix(email-compose): stop copying sent drafts into new drafts"
date: 2026-11-05
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-drafts.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): stop copying sent drafts into new drafts

[#9623](https://github.com/macro-inc/macro/pull/9623), merged 2026-11-05.

## Symptom

Sent replies could reappear as duplicate drafts containing the message that had already
gone out.

## Root cause

A background save that queued and later committed did not advance
`persistedEditVersion`. On seeing the draft sent elsewhere, the composer considered
those acknowledged edits unsaved and copied them into a new draft.

## Fix

`apps/web/src/features/email-compose/primitives/draft-persistence.ts` maps an
acknowledged local draft revision back to the edit it saved. `draft-identity.ts`,
`email-composer.ts`, and `reply-composer.ts` use that acknowledgment to decide which
text still needs preserving.

## How it was found

Telemetry showed a send reaching `SENT` and the same tab creating a replacement reply
draft less than half a second later.

## Prevention

`apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts` and
`apps/web/src/features/email-thread/primitives/email-thread-state.test.ts` cover the
draft acknowledgment and recovery behavior.

## Prior art

None found.
