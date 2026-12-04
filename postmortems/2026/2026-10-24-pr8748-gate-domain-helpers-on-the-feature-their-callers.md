---
pr: 8748
title: "fix(soup): gate domain helpers on the feature their callers compile under"
date: 2026-10-24
area: "soup"
crates:
  - "soup"
paths:
  - ".github/workflows/code_check_cloud_storage.yml"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/domain/models.rs"
  - "tooling/just/rust.just"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/cargo_clippy.sh"
severity: user-facing
source: backfilled
---

# fix(soup): gate domain helpers on the feature their callers compile under

[#8748](https://github.com/macro-inc/macro/pull/8748), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

`cargo clippy -p soup` with `-D warnings` fails on main with 22 dead-code errors when soup is built without features, and with 6 when it's built with `ports` alone. These are domain helpers whose callers live behind a feature. CI and `just clippy` lint soup only with `--all-features`, so nobody saw them, and the list grew with each new helper (#4703, #4736, #6138, #6890, #7521). Builds that compile soup this way only print warnings, because only the lint jobs pass `-D warnings`. So nothing is broken today. It's latent noise that hides real dead code.

## Fix

- **Gate on `ports`:** helpers whose callers are in `domain/service`, which is gated on `ports`. That's the sub-request builders (`impl SoupRequest<Option<EntityFilterAst>>`, `SoupRequest::filters`), `SimpleSortRequest`, `SimpleSortQuery` and its `from_entity_cursor`, the property/CRM filter helpers, and the `contact_listing` and `exclusions` modules. The imports only they use move into one `#[cfg(feature = "ports")]` block. The models test module, which tests the builders, is gated with them.
- **Gate on `outbound`:** `SimpleSortQuery::sort_method`, which only the Postgres repository calls (and the service tests).
- **`expect(dead_code)` when `outbound` is off:** on `SimpleSortRequest` and `SimpleSortQuery`. The service builds them and hands them through the port, but only the outbound repository (and tests) reads their fields. With `ports` alone that's correct, not dead code.
- **New lint runs:** `just clippy` and the CI clippy step (generated from `cargo_clippy.sh`) also run `cargo clippy -p soup --no-default-features` and `--features ports`. CI runs them on full runs and whenever soup is among the changed packages. A workflow-generator test pins that.
- **Docs:** `crates/soup/AGENTS.md` states the gating rule under Checks.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
