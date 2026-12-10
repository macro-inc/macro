---
pr: 495
title: "fix(crm): stop unsent drafts from sharing internal threads with the team"
date: 2026-12-10
area: "crm"
crates:
  - "entity_access"
  - "docs"
paths:
  - ".sqlx/query-0333a760b20b3b2e52fd3958d9be5c0eae2a67f1c1fd7a1f9d310878c8e57b34.json"
  - ".sqlx/query-566eaece8353e0212e74afc7d893d798a9c4b25f8aa6f89a768e04d3333b9205.json"
  - ".sqlx/query-5d4d639e10b99410fd27b9de74908d78c5af15b0c353ae702afb76d1348c9198.json"
  - ".sqlx/query-79d92c4c4021e408090a37048555a984e174171edd4ec4b28dd0bd489906a815.json"
  - ".sqlx/query-8807e29e6f9a48b256df922984413b8a86be25dd3eb89a20042907ba1288dc20.json"
  - ".sqlx/query-bd5c8ea47fdb0fc3b671694c4d3938a13df052517c0a5dda630a950a64d58a66.json"
  - "apps/docs/product/crm.mdx"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access/test.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access/test/batch.rs"
  - "postmortems/2026/2026-12-10-pr495-stop-unsent-drafts-from-sharing-internal-threads-with-the-team.md"
severity: user-facing
source: written
---

# fix(crm): stop unsent drafts from sharing internal threads with the team

[#495](https://github.com/macro-inc/macro-internal/pull/495).

## Symptom

A purely internal thread in a mailbox that shares with CRM became readable by
CRM teammates as soon as someone in it had an unsent reply draft addressed
outside the team's domain, before anything was sent.

## Root cause

The team CRM grant in `entity_access` (`thread_access.rs`, one-thread, batched
and explain statements) requires a participant outside the viewer's email
domain, but its `participants` CTE read every message of the thread, drafts
included, while `crm_email_thread_allowed`, which it calls, already ignored
drafts.

## Fix

The `participants` CTE carries each address's `is_draft`, and the
outside-participant test reads only addresses from messages that aren't
drafts. The opt-out veto keeps counting drafts, as the Team read's hidden veto
does, so the change can only narrow access. The Team read still matched such a
thread through its draft and listed it, which would now fail the record's
Emails list; [#508](https://github.com/macro-inc/macro-internal/pull/508)
makes the Team read require the same outside participant and ships with this
fix.

## How it was found

Code reading while reviewing related CRM email work; not seen by users.

## Prevention

`an_unsent_reply_to_an_outside_address_keeps_an_internal_thread_unshared`
checks the one-thread, batched and explain statements, and the batch fixture
pins the same thread for a member and an admin; both fail without the fix.

## Prior art

- [#370](https://github.com/macro-inc/macro/pull/370) (`postmortems/2025/2025-12-01-pr370-filter-out-drafts-for-shared-threads.md`): a shared-thread view showed the owner's drafts; any new shared-access path has to leave drafts out too.
