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
source: enriched
---

# fix(ci): publish desktop installers independently of updater signing

[#7830](https://github.com/macro-inc/macro/pull/7830), merged 2026-10-09.

## Symptom

New desktop releases had no installers even though the build artifacts existed. The download page consequently served an older release.

## Root cause

The workflow combined installer upload with signing and update publication. Its Nix teardown ran on a hosted runner without a cache mount and killed the runner after signing had failed.

## Fix

Split installer upload into `publish-installers` in `.github/workflows/build_desktop_on_tag.yml` and run signed update publication after it. Remove Nix teardown from the signing job and give that job a 20-minute timeout.

## How it was found

Both publication runs reported loss of communication with the hosted runner.

## Prevention

`xtask_workflows/src/workflows/build_desktop_on_tag/test.rs` verifies publication order, signing independence, and the absence of cache teardown in the hosted publishing job.

## Prior art

- [#7631](https://github.com/macro-inc/macro/pull/7631): Replaced independent installer upload with the signed update publication path.
