---
pr: 12224
title: "fix(deploy): build deps-only artifacts with the real vendored crates"
date: 2026-11-25
area: "deploy"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(deploy): build deps-only artifacts with the real vendored crates

[#12224](https://github.com/macro-inc/macro/pull/12224), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Deploy on Push has failed on every run since the vendored `sqlx-postgres` patch merged. The "Warm shared release deps" and "Warm shared lambda deps" steps build `deployCargoArtifacts` and `lambdaDeployCargoArtifacts`, and both stop in `sqlx-macros-core` with `error[E0425]: cannot find type Postgres in crate sqlx_postgres`.

Crane's `buildDepsOnly` compiles `mkDummySrc`, which stubs every path crate, the `[patch.crates-io]` crates under `vendor/` included. Until now only workspace crates used the patched crates' items, so the empty stubs compiled. `sqlx-macros-core` is a crates.io crate that needs `sqlx-postgres`'s real types. PR CI builds with plain Cargo, so it never saw this.

## Fix

```
before:  buildDepsOnly ── mkDummySrc(src) ── vendor/sqlx-postgres = stub ── sqlx-macros-core fails
after:   buildDepsOnly ── depsDummySrc = mkDummySrc(src) + real vendor/<patched crates>
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
