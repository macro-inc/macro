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
source: enriched
---

# fix(email): poll when every Outlook import round a turn claims is paced

[#12818](https://github.com/macro-inc/macro/pull/12818), merged 2026-12-01.

## Symptom

Outlook folder polls lost throughput when all imports were already at their pacing limits.

## Root cause

Import-first turns stopped when every eligible claim was paced, while finished folders could be polled only on the alternating turns.

## Fix

After an import-first turn gets only paced claims, continue as a longest-due turn. It can poll a finished folder in the otherwise idle turn.

## How it was found

Production enumerate spans increased while actual folder reads fell after the import-first change.

## Prevention

Added paced-claim fallback coverage in `email/src/outbound/mailbox_pg/test/import_pacing.rs`.

## Prior art

- [#12099](https://github.com/macro-inc/macro/pull/12099): Introduced alternating import-first folder turns.
