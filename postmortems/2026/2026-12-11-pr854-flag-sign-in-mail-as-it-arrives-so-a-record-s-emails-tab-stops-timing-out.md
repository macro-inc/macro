---
pr: 854
title: "fix(crm): flag sign-in mail as it arrives so a record's Emails tab stops timing out"
date: 2026-12-11
area: "crm"
crates:
  - "email_outbound"
  - "entity_access_outbound"
  - "crm_outbound"
  - "macro_db_client"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-1d168d6bca7e1fbf520d1c828e92b0255ac8524f042d774b959e96e606f52996.json"
  - ".sqlx/query-566eaece8353e0212e74afc7d893d798a9c4b25f8aa6f89a768e04d3333b9205.json"
  - ".sqlx/query-5d4d639e10b99410fd27b9de74908d78c5af15b0c353ae702afb76d1348c9198.json"
  - ".sqlx/query-76f2b929e876894a0b91d04e6173decbb9c94bc8c7d0e9f0bdd5679fe02833a2.json"
  - ".sqlx/query-8807e29e6f9a48b256df922984413b8a86be25dd3eb89a20042907ba1288dc20.json"
  - ".sqlx/query-a6d0fc968c3850876f3fe0d046ac22c97e9e31da6d4f280b61b6c7339aa8ddc8.json"
  - "Cargo.lock"
  - "crates/databases/crm/outbound/Cargo.toml"
  - "crates/databases/crm/outbound/src/companies_repo/email_privacy/interactions.sql"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_privacy/interaction_parity.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/filters.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/hidden_veto.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/hidden_veto/sign_in.sql"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/team_scope/test.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/team_scope/test/withheld.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/tests.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test/crm_team_read.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test/crm_team_read/hidden.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test/crm_team_read/sign_in.rs"
  - "crates/entities/access/entity_access/outbound/Cargo.toml"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210235103_email_thread_hidden_reason.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210235104_flag_sign_in_threads_on_message_write.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210235105_flag_sign_in_threads_on_recipient_write.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210235106_flag_existing_sign_in_threads.sql"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "postmortems/2026/2026-12-11-pr854-flag-sign-in-mail-as-it-arrives-so-a-record-s-emails-tab-stops-timing-out.md"
severity: user-facing
source: written
---

# fix(crm): flag sign-in mail as it arrives so a record's Emails tab stops timing out

[#854](https://github.com/macro-inc/macro-internal/pull/854).

## Symptom

A CRM company record's Emails tab, filtered to the reader's own mail, timed
out on dev for a company whose domain covers much of the reader's mailbox. The
read hit the Team read's 10 s budget and then the statement timeout, and the tab
showed an error.

## Root cause

Two costs stacked on the same per-thread match. First, #798 hid Macro's sign-in
mail with a read-time check that walked every message and participant of each
candidate thread against the sign-in sender list. Sign-in threads also match a
Macro-domain record through the sign-in sender, so they were walked and only
then rejected. On the measured read that added 58 threads and about 30 ms per
thread. Second, on Postgres 18 (dev; production runs 14) the record match's
recipient lookup, `mr.message_id = m.id AND mr.recipient_type = 'CC'`, was
planned as a skip scan of the recipients' (contact_id, message_id) index, with
hundreds of index descents per message, instead of the primary key. The read
already ran about 27 s before #798; #798 took it to about 42 s.

## Fix

Sign-in threads are flagged when their mail is written: `email_threads` gains
`hidden_reason`, an enum, and row triggers on `email_messages` and
`email_message_recipients` set it for any writer, including old code during the
deploy. A migration flags the threads that already hold sign-in mail.
`crm_email_thread_allowed`, every Team read stream, and the interaction scan
skip flagged threads, so no read walks messages to find them, and #798's
read-time checks are removed. The recipient match now reads a message's
recipients by `message_id` behind `OFFSET 0` and tests the role after that
fence, so Postgres 18 reads the primary key again.

## How it was found

A dev walk of #798 on a Macro-domain company record; EXPLAIN (ANALYZE, BUFFERS)
of the read on dev, with #798's shape against the one before it and a control
query at the same moment.

## Prevention

Tests pin the new behaviour: a new sign-in message flags an existing thread
(sender, recipient-only, a moved message), the backfill flags old threads, the
database's sign-in addresses equal `SIGN_IN_SENDERS`, a plan test shows a
flagged thread's messages are not read, and the interaction scan skips a
flagged thread. A SQL-shape test keeps the recipient role outside the
recipient fetch. CI's Postgres 14 never plans the skip scan, so that test
pins the shape rather than the plan.

## Prior art

- #11064 fenced sparse recipient lookups in the same filters; its rule that
  role-restricted address supersets keep joined SQL still holds (supersets are
  unchanged here).
- #11008 fetched competing copies by primary key behind `OFFSET 0` and tested
  the other columns after the fence: the same shape as the recipient fix.
- #14915 and #8682 fixed planner flips in list queries with fenced lateral
  primary-key lookups and EXPLAIN tests.
- #10834 bounded `thread_access.rs` checks to key-driven shapes; any per-thread
  check there needs one.
- #12509 introduced `hidden_veto` and recorded that the Team listing and the
  opening check must stay equivalent; the flag sits in `crm_email_thread_allowed`
  so both read it.
