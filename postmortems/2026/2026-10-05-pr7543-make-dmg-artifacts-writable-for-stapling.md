---
pr: 7543
title: "fix(ci): make DMG artifacts writable for stapling"
date: 2026-10-05
area: "ci"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - ".github/workflows/build_dmg_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/collect_dmg.sh"
severity: ci
source: enriched
---

# fix(ci): make DMG artifacts writable for stapling

[#7543](https://github.com/macro-inc/macro/pull/7543), merged 2026-10-05.

## Symptom

The macOS release workflow failed with stapler error 73 after notarization had been
accepted.

## Root cause

Copying the Nix-built DMG preserved read-only permissions, so the staple step could not
write Apple's ticket.

## Fix

`tooling/xtask/crates/xtask_workflows/src/workflows/scripts/collect_dmg.sh` makes the
copied DMGs writable. Both generated desktop release workflows run that permission
change before stapling.

## How it was found

The staple step returned error 73 on the notarized DMG.

## Prevention

No new regression test added.

## Prior art

- [#7524](https://github.com/macro-inc/macro/pull/7524): Adds the macOS release notarization and stapling flow.
