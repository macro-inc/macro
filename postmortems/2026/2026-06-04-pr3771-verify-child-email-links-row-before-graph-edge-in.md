---
pr: 3771
title: "fix(email): verify child email_links row before graph edge in /email/init"
date: 2026-06-04
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
  - "rust/cloud-storage/macro_db_client/src/in_progress_user_link.rs"
  - "rust/cloud-storage/macro_db_client/src/macro_user_links.rs"
  - "rust/cloud-storage/macro_db_client/src/macro_user_links/test.rs"
severity: user-facing
source: enriched
---

# fix(email): verify child email_links row before graph edge in /email/init

[#3771](https://github.com/macro-inc/macro/pull/3771), merged 2026-06-04.

## Symptom

Delegating an inbox that the child had never connected returned HTTP 400 after persisting partial delegation state.

## Root cause

`email_service/src/api/email/init.rs` inserted the graph edge and removed the pending link before looking up the child's `email_links` row.

## Fix

Check the child's inbox link before modifying the graph. Insert the edge and remove the pending link in one transaction, and propagate deletion or commit failures.

## How it was found

_not recorded_

## Prevention

`macro_db_client/src/macro_user_links/test.rs` adds `insert_edge_within_transaction_commits` to check visibility after commit.

## Prior art

None found.
