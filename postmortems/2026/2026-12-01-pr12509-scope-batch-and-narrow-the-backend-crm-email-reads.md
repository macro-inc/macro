---
pr: 12509
title: "fix(crm): scope, batch and narrow the backend CRM email reads"
date: 2026-12-01
area: "crm"
crates:
  - "document_storage_service"
  - "email"
  - "email_e2e"
  - "entity_access"
  - "graphql_email"
  - "graphql_soup_filter_input"
  - "item_filters"
paths:
  - ".sqlx/query-5f5344c42123882cfc95286b3f0574fac843a8f1c3b71a9c5fbb10723cf30f04.json"
  - ".sqlx/query-bd5c8ea47fdb0fc3b671694c4d3938a13df052517c0a5dda630a950a64d58a66.json"
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_crm_hidden_contact_copies.sql"
  - "crates/email/fixtures/email_crm_hidden_contacts.sql"
  - "crates/email/fixtures/email_crm_scope_company.sql"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/hidden_veto.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/hidden_veto/addresses.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/hidden_veto/passes.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query/scope_tree.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_team_read.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_team_read/hidden.rs"
  - "crates/email_e2e/tests/crm.rs"
  - "crates/entity_access/AGENTS.md"
  - "crates/entity_access/src/domain/models.rs"
  - "crates/entity_access/src/domain/ports.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/domain/service/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access/test/batch.rs"
  - "crates/graphql_email/AGENTS.md"
  - "crates/graphql_email/src/loaders.rs"
  - "crates/graphql_email/src/loaders/test.rs"
  - "crates/graphql_email/src/loaders/thread_access.rs"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/graphql_soup_filter_input/src/test.rs"
  - "crates/item_filters/src/ast/email.rs"
  - "crates/item_filters/src/ast/tests.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
  - "services/document_storage_service/src/api/graphql_soup.rs"
severity: user-facing
source: backfilled
---

# fix(crm): scope, batch and narrow the backend CRM email reads

[#12509](https://github.com/macro-inc/macro/pull/12509), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Three backend changes to CRM email reads, previously separate PRs on `main`, collapsed into one so they can be reviewed, deployed and merged together. They are the server prerequisites for moving the web client's CRM email tabs to GraphQL (collapsed PR 8), so this PR deploys first.

Each original PR's commits are merged in unchanged (ordinary merge commits, no squash or rebase), so their history and review threads stay reachable. The originals stay open until the collapse is approved.

## Fix

- **#12415: a CRM-scoped preview read matches only the scope's records.** `item_filters::ast::email::require_crm_scope` ANDs the scope's any-direction tree into the query unless it is already a top-level conjunct. `get_email_thread_previews_impl` applies it to initial and continuation requests whenever a CRM scope is present. Typed REST requests keep the same `Arc`, so their SQL is unchanged. The GraphQL `crmScope` input now validates and lowercases like REST.
- **#12429: one batched access check per page of email threads.** `entity_access::get_threads_access` runs the per-thread owned, share and CRM SQL over a list of ids, and the GraphQL metadata, Mail projection and content loaders share one request-scoped access DataLoader. A 100-row CRM page goes from 567 statements to 18 with identical per-thread decisions. A failed statement refuses only the threads it covered.
- **#12430: a CRM Team email list shows a reader only threads the opening check lets them open.** `email_pg_repo/dynamic/query/hidden_veto.rs` leaves out, for a plain member, teammate threads that copy a hidden contact or a contact of a hidden company, and for every reader, contacts of sync-off companies, drafts included. Owners, admins and every reader's own inboxes are unaffected. This only narrows what is listed.

Each original PR's body has the full design, the database review tables and the measurements; they apply here unchanged (see Verification).

## How it was found

_not recorded_

## Prevention

Carried from the originals, measured on their own heads:

- #12415: the sqlx `scope_tree` cases (every case in Inbox and All Mail) failed 4 of 5 on `main` and pass with the change; `item_filters` and `graphql_soup_filter_input` unit tests.
- #12429: a differential test against the single-thread check over 240 viewer × thread pairs, chunk counts 1–8 over 1,300 batched answers, six deliberate breaks each caught, and partial-failure tests on a real database. Statement counts and timings are in its database review table.
- #12430: sqlx `crm_team_read/hidden.rs` (red on `main`, 7 of 8 failed) and the competing-copies tests; email e2e `a_member_lists_no_teammate_thread_with_a_hidden_contact` on Gmail and Outlook, all 12 CRM scenarios green and 20/20 under `--stress-count 20`. Timings and the cost plan for the slow member shape are in its body.

On this branch (`ffeaf59f027`), with database tests on a scratch Postgres migrated from this tree: `item_filters` 88 passed, `graphql_soup_filter_input` 23, `entity_access` 674, `graphql_email` 72, `email` 1,976. The first `entity_access` and `email` runs lost 9 and 35 tests to `PoolTimedOut` while creating test databases; those tests passed when rerun with 4 threads. `cargo check -p document_storage_service --tests`, clippy with `-Dwarnings` on the changed crates and `document_storage_service`, `cargo fmt --check`, `just check` and `just pr-privacy` pass. No hot-path code changed in a conflict resolution, so timings were not rerun.

## Prior art

_not recorded_
