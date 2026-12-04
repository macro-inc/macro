---
pr: 12818
title: "fix(email): poll when every Outlook import round a turn claims is paced"
date: 2026-12-01
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_pacing.rs"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: backfilled
---

# fix(email): poll when every Outlook import round a turn claims is paced

[#12818](https://github.com/macro-inc/macro/pull/12818), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Every other folder turn of an Outlook sync loop takes import rounds first (#12099), and when every importing mailbox already has its import queued, each of the eight rounds such a turn tries comes back paced and the turn reads nothing, so polls of finished folders got only half the turns: after that change shipped, enumerate spans in production tripled (about 30,000 to 95,000 an hour) while folder passes that read Graph fell from about 3,500 to 2,000 per 10 minutes. An import-first turn whose claims all come back paced now goes on as a longest-due turn and reads the longest-due folder instead. No SQL changes: the fallback runs the existing longest-due stream claim (one row off `email_sync_streams_claim`, `FOR UPDATE SKIP LOCKED`), at most eight more times per turn and in practice once, in place of a turn that ended without reading.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
