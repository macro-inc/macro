---
pr: 11704
title: "fix(contacts): read address-book names through the viewer's mailboxes"
date: 2026-11-20
area: "contacts"
crates:
  - "macro_db_client"
paths:
  - ".sqlx/query-039cee00e19f73d0699d04933834137f83b5eae4755d35e04355a43e780295a9.json"
  - ".sqlx/query-f380bb436b98b88fcea7f017a0677f3cfd1df62693d899f49174c8c4063d574e.json"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/src/user/get_user_name.rs"
  - "crates/macro_db_client/src/user/get_user_name/names_with_email.sql"
  - "crates/macro_db_client/src/user/get_user_name/tests.rs"
severity: user-facing
source: enriched
---

# fix(contacts): read address-book names through the viewer's mailboxes

[#11704](https://github.com/macro-inc/macro/pull/11704), merged 2026-11-20.

## Symptom

Name enrichment for a page of contact results could take seconds instead of milliseconds under some database statistics.

## Root cause

The per-contact fallback joined `email_links` inside the lateral lookup, allowing a trigram search across other mailboxes before filtering by viewer.

## Fix

Materialize the viewer's mailbox IDs once in `names_with_email.sql` and look up each contact by mailbox ID and address. Use `query_file!` in `get_user_name.rs` with the same name precedence.

## How it was found

Query plans reproduced roughly 250,000 buffer hits on a 500-contact batch with skewed statistics.

## Prevention

`macro_db_client/src/user/get_user_name/tests.rs` verifies mailbox-address index conditions under custom and generic plans.

## Prior art

None found.
