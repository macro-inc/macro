---
pr: 8184
title: "fix(desktop): publish update feed from release commit"
date: 2026-10-19
area: "desktop"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/publish_desktop_updates.sh"
severity: ci
source: enriched
---

# fix(desktop): publish update feed from release commit

[#8184](https://github.com/macro-inc/macro/pull/8184), merged 2026-10-19.

## Symptom

First publication of the stable desktop update feed could fail. Retrying a publication at the same version could stop before marking the release latest.

## Root cause

The workflow used a release target GitHub would not accept for bootstrapping, and its version guard grouped equal and newer feed versions together.

## Fix

Use the checked-out release commit SHA as the target in `build_desktop_on_tag`. Let a matching equal-version rerun finish promotion while rejecting older releases.

## How it was found

_not recorded_

## Prevention

Test bootstrap, equal-version recovery, and older-version rejection in `tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs`.

## Prior art

None found.
