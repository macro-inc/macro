---
pr: 13915
title: "fix(call): build the call crate without its ports feature again"
date: 2026-12-04
area: "call"
crates:
  - "call"
paths:
  - "crates/comms/call/core/src/models.rs"
  - "postmortems/2026/2026-12-04-pr13915-build-the-call-crate-without-its-ports-feature-again.md"
severity: internal
source: written
---

# fix(call): build the call crate without its ports feature again

[#13915](https://github.com/macro-inc/macro/pull/13915), merged 2026-12-04.

## Symptom

Dev deploys failed: crates that depend on `call` with `default-features = false` and without `ports` (`models_soup`, `webhook`, `soup_realtime`) no longer compiled.

## Root cause

#13485 added `CallRecord::list_reach` in `domain/models.rs`, which is always compiled, returning `entity_access_core::models::CallListReach`; `entity_access` is an optional dependency only the `ports` feature enables.

## Fix

`list_reach` is compiled only with `ports`, like the domain service that is its only caller.

## How it was found

The Deploy on Push run on `main` failed to build.

## Prevention

None added here: PR CI builds the workspace with default features, so a crate's reduced feature sets are only built by deploys. A `cargo check` of each crate's `--no-default-features` (or the feature sets its dependents use) in PR CI would catch it.

## Prior art

- #13671: the same failure for `crm` earlier the same day (an always-compiled item using a `ports`-only dependency).
