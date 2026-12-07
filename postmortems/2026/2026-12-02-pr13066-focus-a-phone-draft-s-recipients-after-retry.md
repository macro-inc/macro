---
pr: 13066
title: "fix(email): focus a phone draft's recipients after Retry"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/constants.ts"
  - "apps/web/src/features/email-compose/views/compose-recipients.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): focus a phone draft's recipients after Retry

[#13066](https://github.com/macro-inc/macro/pull/13066), merged 2026-12-02.

## Symptom

After a successful Retry on a phone draft with recipients, focus could fall to the page body.

## Root cause

The retry handoff looked only for the To input. The mobile recipient row shows a summary button when recipients are already set.

## Fix

`email-compose.tsx` falls back to the To summary button when the input is absent. `compose-recipients.tsx` gives the summary an accessible name beginning with its field.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/views/email-compose.test.tsx` updates draft retry and focus coverage.

## Prior art

- [#12939](https://github.com/macro-inc/macro/pull/12939): Added the retry focus handoff that assumed a To input.
