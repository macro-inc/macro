---
pr: 14783
title: "fix(crm): align copied company Stage hiding with copy precedence"
date: 2026-12-08
area: "crm"
crates:
  - "properties"
  - "crm"
  - "backend_integration_tests"
paths:
  - ".sqlx/query-08a385e854c22d07a0de96e257043b72ec9a1c85517ed0d223c33fadc17a0cca.json"
  - ".sqlx/query-e53d10e419f32727c3e025726640ea4043c017788c6d0e506cb0cdeff5b7d0e0.json"
  - "crates/databases/crm/SALES_BACKFILL.md"
  - "crates/databases/properties/AGENTS.md"
  - "crates/databases/properties/outbound/src/company_deal_copies.rs"
  - "crates/testing/backend_integration_tests/tests/crm/company_deal_copy.rs"
  - "crates/testing/backend_integration_tests/tests/crm/sales_backfill.rs"
  - "postmortems/2026/2026-12-08-pr14783-align-copied-company-stage-hiding-with-copy-precedence.md"
severity: user-facing
source: written
---

# fix(crm): align copied company Stage hiding with copy precedence

[#14783](https://github.com/macro-inc/macro/pull/14783).

## Symptom

On teams with customized deal stages, some companies continued to show a frozen legacy Stage property in Record details whose edits and removals were rejected even though the company's deal had already been copied into a pipeline.

## Root cause

`copied_properties` in `crates/databases/properties/outbound/src/company_deal_copies.rs` resolved a system Stage row only through `team_crm_settings.legacy_stage_ids` and otherwise fell back to the raw system Stage option label. The company-deal copy (`20261203180632` / `20261205012340` / `20261207220157`) instead resolved the company's effective Stage using direct team `Deal Stage` precedence, then `legacy_stage_ids`, then case-insensitive team option label matching. When a company held both a direct team Stage and an older system Stage, the direct row hid while the stale system Stage disagreed with `stage_label` and remained visible.

## Fix

Updated `copied_properties` (shared by single, bulk, GraphQL, and toolset company property reads) to resolve Stage using the copy's exact precedence while preserving the snapshot equality and non-null `stage_label` guards for whichever Stage source wins, requiring custom `Deal Stage` definitions to belong to the company's team, and fencing per-company probes behind `LATERAL ... OFFSET 0`. Refreshed `.sqlx/` metadata and documented the read-proof rule in `SALES_BACKFILL.md` and `crates/databases/properties/AGENTS.md`.

## How it was found

A user report of an uneditable Stage on copied companies, confirmed by comparing `copied_properties` against the copy migrations and reproducing the mismatch in an integration test.

## Prevention

Extended `customized_stages_copy_as_the_record_showed_them` and added `read_proof_follows_copy_stage_precedence_and_guards` in `crates/testing/backend_integration_tests/tests/crm/company_deal_copy.rs`, covering direct-over-system precedence with and without `legacy_stage_ids`, label fallback and label-fallback renames, direct option renames, post-copy direct writes, null recorded labels, cross-team definitions, teams without custom stages, and duplicate IDs. Measured fresh and stale query plans on PostgreSQL 14.

## Prior art

- [#14100](https://github.com/macro-inc/macro/pull/14100) `postmortems/2026/2026-12-05-pr14100-preserve-uncopied-company-deal-values.md`: property reads must hide company deal values only when the ledger proves the current snapshot and resolved stage label were copied.
- [#6273](https://github.com/macro-inc/macro/pull/6273) `postmortems/2026/2026-09-09-pr6273-map-seeded-stages-back-to-their-default-stage-id.md`: custom team stages take precedence over legacy system stages via `legacy_stage_ids` and label fallback.
- [#6270](https://github.com/macro-inc/macro/pull/6270) `postmortems/2026/2026-09-08-pr6270-include-team-deal-stage-values-in-the-bulk-loader.md`: single and bulk property reads must agree on team `Deal Stage` resolution.
- Pattern: read paths that reimplement custom-stage resolution independently of the writer or copy diverge on precedence when companies carry both system and team `Deal Stage` rows.
