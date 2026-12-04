---
pr: 7830
title: "fix(ci): publish desktop installers independently of updater signing"
date: 2026-10-09
area: "ci"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs"
severity: ci
source: backfilled
---

# fix(ci): publish desktop installers independently of updater signing

[#7830](https://github.com/macro-inc/macro/pull/7830), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p xtask_workflows` — 66 passed, including three new tests asserting installer publication does not depend on signing, that the updater publish is serialized behind it, and that the hosted publish runner skips the cache teardown.
- `cargo x workflows` regenerates `build_desktop_on_tag.yml` cleanly; `just check` passes.

## Prior art

_not recorded_
