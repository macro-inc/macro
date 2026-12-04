---
pr: 7674
title: "fix(forms): start the protection-upgrade test from an empty public schema"
date: 2026-10-07
area: "forms"
crates:
  - "forms"
paths:
  - "crates/forms/src/outbound/pg_forms_repo/test/protections.rs"
severity: user-facing
source: enriched
---

# fix(forms): start the protection-upgrade test from an empty public schema

[#7674](https://github.com/macro-inc/macro/pull/7674), merged 2026-10-07.

## Symptom

The Rust test job on main failed the forms protection upgrade test with a missing migration version.

## Root cause

CI cloned tests from a pre-migrated template. The protection upgrade test disables automatic migrations and replays an earlier migration sequence, which conflicted with the inherited schema.

## Fix

`protections.rs` recreates an empty public schema within the test database before replaying migrations. The test now controls its starting schema with either CI template.

## How it was found

The main Rust job reported `VersionMissing(20261006165503)` for the forms test.

## Prevention

`crates/forms/src/outbound/pg_forms_repo/test/protections.rs` resets the schema in `protection_upgrade_refuses_legacy_retyped_metadata_without_freezing_it`.

## Prior art

- [#7588](https://github.com/macro-inc/macro/pull/7588): switched CI to a pre-migrated test database template.
- [#7478](https://github.com/macro-inc/macro/pull/7478): added the self-migrating protection upgrade test.
