---
pr: 273
title: "fix(crm): restore email sharing after reconnect and re-homed previews"
date: 2026-12-09
area: "crm"
crates:
  - "crm"
  - "backend_integration_tests"
paths:
  - ".sqlx/query-00cba16676bf77b028ddcbfe53d773f79d8bfd5a5c9d8a5656f0d8ceb918c0ab.json"
  - ".sqlx/query-02895bcaa57c9b013a36a9a139c15376ac730d979ea51309e153b87cae0ecb0c.json"
  - ".sqlx/query-0e1935ca65a5127d1fb4723cad7804bbf19e8f9a5ba33c6ff17c2965a60b8690.json"
  - ".sqlx/query-1922617e17faec370f18347b21cad1cad9066e685feb7923addeaa2264967a28.json"
  - ".sqlx/query-1ea3e456132d43dfad454c08c90a92f412752a08410843b3abb23959bbd3c30c.json"
  - ".sqlx/query-2b8a29e0baf0e3a3952782a7775d321dc8b58be88a38b2c17e7e4921900026fa.json"
  - ".sqlx/query-59220a3b21a111152b517d3c008c4496b403d92ec3cf70a46143a2ca3d9671cd.json"
  - ".sqlx/query-610048e6e41bf1302463740410efd7d1ff730fa3fea3b1c2938932537539ed08.json"
  - ".sqlx/query-6bc8b32a14fc53dac797f28b6d9f6ead6b4093e410788e8cc3797cbc66cc15e1.json"
  - ".sqlx/query-72d70bf2e82cc2f1b180308e2b5fd12a1359786a63426e5bd59604f083eea972.json"
  - ".sqlx/query-7ac7543c1c8149ee7a5d61266466a558993cc3f5d2bf3a8f6114f73803f3da22.json"
  - ".sqlx/query-918b193f3cd323adee4d24e454b5723ce9def1a4faca211d09fe770bc8a2cfe2.json"
  - ".sqlx/query-9a503bc92d5a0d556e057e7d4a0cb732fc21cec06dd06ba57a482f770656509e.json"
  - ".sqlx/query-a40cf9a4543e61d5fe91f976348c05f1625dee5200bba1554a3903ca24c525bb.json"
  - ".sqlx/query-b069680af9e2f0de4d318047bcb1e5b5f1a21e954d4e67c3f69b80930d96335c.json"
  - ".sqlx/query-b36d594e90464c7936790c592fdd88efea0dbfb03416b042de390c19b31a9da7.json"
  - ".sqlx/query-b6cdd415d186824eea23ee5c8f771822ede4717461c43a1465fa006dec0ed178.json"
  - ".sqlx/query-b98155909d8bcbfee6b48f887bd3fa4606c0e1def11563d32ed84ab4b70a339e.json"
  - ".sqlx/query-b99ef9138ed5b053039b0315c88e724af050287648aa78424d90a9e220f61d74.json"
  - ".sqlx/query-d218b08206ddc0b8d5dda248a914ec243cc6666217155e40bfd5c7e1fd87f014.json"
  - ".sqlx/query-d96f4e948c12d657d9f358f45c36ca03cffe5818eb5c2421782bf43220626abb.json"
  - ".sqlx/query-e2e23833e78968c3fa091be66eb8a609a3c4fb4c86fcf84c87150c31229a8cbc.json"
  - ".sqlx/query-e97cd524210d5ffe2172b67c2fb190609ba92e6a23db52cfd0861d9d12d68970.json"
  - ".sqlx/query-f857daba6f9a7191fd7234365d5b2fcece46c4f0519154da17702a4359202475.json"
  - ".sqlx/query-fcb9633db5a6e3a7bb530ccc02619fc377fbd08b59a630d2a59712085198752d.json"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/authoring.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/envelopes.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/history.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/preview.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/schedule.sql"
  - "crates/databases/crm/outbound/src/companies_repo/email_privacy.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_policy.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_policy/envelopes.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/email_policy.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/email_policy/preview.rs"
  - "postmortems/2026/2026-12-09-pr273-restore-email-sharing-after-reconnect-and-re-homed-previews.md"
severity: user-facing
source: written
---

# fix(crm): restore email sharing after reconnect and re-homed previews

[#273](https://github.com/macro-inc/macro-internal/pull/273).

## Symptom

Re-enabling CRM email sharing after disconnecting a primary mailbox that had used selective sharing rules and connecting a new primary mailbox failed through both `PUT /crm/email-privacy` (HTTP 500) and `PUT /crm/email-privacy/policy` (HTTP 400). Separately, previewing CRM email sharing rules on a mailbox that moved to another team member before saving a policy failed on every attempt with HTTP 409 (`EmailPolicyConflict`).

## Root cause

In `#14801`, writers switched to per-mailbox unique keys while `(team_id, user_id)` remained the primary key. `SetConsent { enabled: true }` updated `crm_email_consent.link_id` in place on the member's disabled row, tripping trigger `crm_email_consent_10_legacy` (`ERRCODE 55000`) when the previous primary was in `selected` mode and transferring the old primary's `consent_incarnation` when in `all` mode; meanwhile `observe` joined `crm_email_consent` by `(team_id, user_id)` and remained pinned to the disconnected link. In `start_email_preview` and sibling per-link `ON CONFLICT` writers, conflict updates omitted `user_id = EXCLUDED.user_id, owner_kind = EXCLUDED.owner_kind` and did not clear a previous owner's preview row on the target link, leaving `user_id` bound to the former mailbox owner.

## Fix

Added `clear_superseded_member_primary_state` in `companies_repo/email_policy/authoring.rs` and called it from both `SetConsent { enabled: true }` (removing the in-place `link_id` `UPDATE`) and `initialize_policy_identity` to delete disabled different-link slot state before inserting fresh consent for the replacement primary. Updated `observe` to resolve the target mailbox via a `default_link` priority CTE (live consented primary, then live connected primary, then existing member-consented link), scoped `open_email_policy` and `audit_page` by `link_id`, and added superseded different-owner deletes plus `user_id = EXCLUDED.user_id, owner_kind = EXCLUDED.owner_kind` across `preview.rs`, `envelopes.rs`, `history.rs`, and `schedule.sql`.

## How it was found

Post-merge code review of `#14801`, reproduced in PostgreSQL 14 integration tests before applying the fix.

## Prevention

Added PostgreSQL repository and HTTP integration tests in `crates/databases/crm/outbound/src/companies_repo/test/email_policy.rs`, `test/email_policy/envelopes.rs`, and `crates/testing/backend_integration_tests/tests/crm/http/email_policy{,/preview}.rs` covering `selected`-mode primary reconnect opt-in over both endpoints, `all`-mode primary reconnect incarnation and audit isolation, and re-homed mailbox rule previews.

## Prior art

- [#13348](https://github.com/macro-inc/macro/pull/13348) `postmortems/2026/2026-12-03-pr13348-record-stop-sharing-from-settings-in-the-sharing.md`: legacy `SetConsent` writes in `companies_repo/email_privacy.rs` share `crm_email_consent` and `crm_email_policy_audit` with the selective policy API, so `(link_id, consent_incarnation, policy_version)` must stay bound to each mailbox lifetime.
