---
pr: 11820
title: "fix(email-focus): read recent contacts once and sweep past a failing inbox"
date: 2026-11-23
area: "email-focus"
crates:
  - "email"
  - "email_focus_worker"
paths:
  - ".sqlx/query-1a469498d60cc8ea0eb40f8b05ef424d6106c544217e851430df43ea2f45cdf8.json"
  - ".sqlx/query-678a3d2fa4a1c6addbd1b3ba9846a732bdb18312128c53c77c4c075c877a9a6b.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/focus/service.rs"
  - "crates/email/src/domain/focus/service/test.rs"
  - "crates/email/src/outbound/focus_pg.rs"
  - "crates/email/src/outbound/focus_pg/test.rs"
  - "docs/runbooks/email-focus.md"
  - "services/email_focus_worker/src/inbound/sweep.rs"
  - "services/email_focus_worker/src/metrics.rs"
severity: user-facing
source: enriched
---

# fix(email-focus): read recent contacts once and sweep past a failing inbox

[#11820](https://github.com/macro-inc/macro/pull/11820), merged 2026-11-23.

## Symptom

Focus stale-thread reads could time out in a large inbox, and subsequent inboxes would be skipped by that sweep.

## Root cause

The query probed each sender's recipient history for every candidate thread, and the sweep propagated the first inbox read failure.

## Fix

Compute the owner's recent contact set once in the Focus PostgreSQL path and check thread senders against it. Count an inbox read failure and continue sweeping subsequent inboxes.

## How it was found

Focus latency measurements and a large inbox query timeout identified the slow read.

## Prevention

Update sweep and query coverage in `crates/email/src/domain/focus/service/test.rs` and `outbound/focus_pg/test.rs`.

## Prior art

None found.
