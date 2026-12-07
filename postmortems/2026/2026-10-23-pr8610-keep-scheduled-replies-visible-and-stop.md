---
pr: 8610
title: "fix(email-compose): keep scheduled replies visible and stop duplicating quoted threads"
date: 2026-10-23
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
severity: user-facing
source: enriched
---

# fix(email-compose): keep scheduled replies visible and stop duplicating quoted threads

[#8610](https://github.com/macro-inc/macro/pull/8610), merged 2026-10-23.

## Symptom

Scheduled replies could vanish until reload, and sending a reloaded reply could append the quoted thread a second time.

## Root cause

The inline composer discarded its state after scheduling. Quote detection relied on editor markers that server sanitization removed from the persisted draft.

## Fix

`reply-composer.ts` keeps the scheduled draft visible and locked. It recognizes the quote from the saved body so a restored reply can be sent without appending another quote.

## How it was found

_not recorded_

## Prevention

`compose-persistence.test.ts` covers a reloaded reply's quote and `send-schedule.test.ts` checks visible scheduled state.

## Prior art

None found.
