---
pr: 12124
title: "fix(email): don't report a sent draft's lost save as a sync failure"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/draft-sync.fuzz.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
severity: user-facing
source: enriched
---

# fix(email): don't report a sent draft's lost save as a sync failure

[#12124](https://github.com/macro-inc/macro/pull/12124), merged 2026-11-25.

## Symptom

A draft could show a sync failure after being sent and reloading the page.

## Root cause

The send superseded an in-flight save, but startup reconciliation saw the absent queue entry and marked the local draft unconfirmed.

## Fix

`local-drafts.ts` checks `emailSendOwnsDraft` before marking a missing save entry failed. A draft owned by the send can settle through that send.

## How it was found

The draft-sync fuzzer found the failure across reload.

## Prevention

`draft-sync.fuzz.test.ts` replays the minimized case where a save loses to a send.

## Prior art

None found.
