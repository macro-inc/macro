---
pr: 13160
title: "fix(search): leave out Outlook threads trashed before the provider confirms"
date: 2026-12-02
area: "search"
crates:
  - "email"
  - "email_db_client"
  - "search_service"
paths:
  - ".sqlx/query-875e3aac69ee13fbe0724c31ea730d0a19ef44d0e6017255c175f797ea8941bf.json"
  - ".sqlx/query-ee347fd5218325f5837fef3721e0ed9a8498db13e2bee2766562d28e23617ff9.json"
  - "crates/email/src/outbound/email_pg_repo/test/folders.rs"
  - "crates/email_db_client/src/user_history.rs"
  - "crates/search_service/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(search): leave out Outlook threads trashed before the provider confirms

[#13160](https://github.com/macro-inc/macro/pull/13160), merged 2026-12-02.

## Symptom

Trashed Outlook threads could remain in search until the projection worker published the trash state.

## Root cause

Search enrichment checked the Gmail trash label but did not read Outlook's pending or provider mailbox state for the latest message.

## Fix

Read the latest message's pending trash state first, followed by confirmed mailbox state and the Gmail trash label. Drop trashed threads even when the index still contains them.

## How it was found

_not recorded_

## Prevention

Add `outlook_trash_leaves_search_before_its_projection_runs` in `crates/email/src/outbound/email_pg_repo/test/folders.rs`.

## Prior art

None found.
