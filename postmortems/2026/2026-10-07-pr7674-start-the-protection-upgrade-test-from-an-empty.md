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
source: backfilled
---

# fix(forms): start the protection-upgrade test from an empty public schema

[#7674](https://github.com/macro-inc/macro/pull/7674), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the Rust `test` job on main. #7588 made CI clone every `#[sqlx::test]` database from a pre-migrated `template1`; the new forms test `protection_upgrade_refuses_legacy_retyped_metadata_without_freezing_it` (`migrations = false`, from #7478) replays migrations up to a version itself, so it failed with `VersionMissing(20261006165503)`. It now starts from an empty `public` schema, like the other self-schema tests.

Validation: all 212 `forms` tests pass against Postgres 18 with both a vanilla and a pre-migrated `template1`; this was the only `migrations = false` test on main without the reset.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
