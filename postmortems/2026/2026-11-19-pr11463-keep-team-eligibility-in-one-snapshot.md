---
pr: 11463
title: "fix(email): keep team eligibility in one snapshot"
date: 2026-11-19
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_crm_long_selected_thread.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/selected_allowed.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/selected_match.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/selected_participants.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/selected.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/selected/participants.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/design/crm-selective-email-contribution.md"
severity: user-facing
source: enriched
---

# fix(email): keep team eligibility in one snapshot

[#11463](https://github.com/macro-inc/macro/pull/11463), merged 2026-11-19.

## Symptom

A Team email request could serve a General fallback page using policy that its earlier discovery did not check.

## Root cause

The reader opened a new transaction after checking contribution modes and selected-rule discovery. The selected query also expanded the same participants independently for inclusion and vetoes.

## Fix

The General reader keeps discovery and page execution in one repeatable-read snapshot. The selected reader shares a complete non-draft participant set between both checks and deduplicates domains.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/selected.rs` covers snapshot transitions and `test/selected/participants.rs` covers a later participant veto.

## Prior art

- [#11459](https://github.com/macro-inc/macro/pull/11459): bounded selected-rule discovery, which this fix keeps in the page snapshot.
