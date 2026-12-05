---
pr: 11996
title: "fix(email-focus): look up candidate senders before reading sent mail"
date: 2026-11-24
area: "email-focus"
crates:
  - "email"
paths:
  - ".sqlx/query-0914c64a0626a2810d6dc5a0760db7466c252049079ff1854ab5a4511063744f.json"
  - ".sqlx/query-678a3d2fa4a1c6addbd1b3ba9846a732bdb18312128c53c77c4c075c877a9a6b.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/focus_pg.rs"
  - "crates/email/src/outbound/focus_pg/test.rs"
severity: user-facing
source: enriched
---

# fix(email-focus): look up candidate senders before reading sent mail

[#11996](https://github.com/macro-inc/macro/pull/11996), merged 2026-11-24.

## Symptom

The Focus sweep's stale-thread query p95 rose from about 0.57 seconds to 3.7–8 seconds.

## Root cause

`stale_threads` built the owner's recent contacts from sent mail before restricting the read to candidate senders.

## Fix

Materialize stale candidates first in `focus_pg.rs`, collect their senders, and limit the sent-recipient check to those IDs. Keep existing recent-contact rules.

## How it was found

Production database statistics showed longer query times and more disk reads after the previous rewrite.

## Prevention

Updated realistic recent-contact cases in `email/src/outbound/focus_pg/test.rs`.

## Prior art

- [#11820](https://github.com/macro-inc/macro/pull/11820): Changed the Focus sweep to read recent contacts once per page.
