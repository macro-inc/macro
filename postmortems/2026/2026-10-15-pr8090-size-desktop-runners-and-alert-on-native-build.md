---
pr: 8090
title: "fix(ci): size desktop runners and alert on native build failures"
date: 2026-10-15
area: "ci"
crates: []
paths:
  - ".github/actionlint.yaml"
  - ".github/workflows/alert-native-build-failures.yml"
  - ".github/workflows/build_appimage_on_tag.yml"
  - ".github/workflows/build_desktop_on_tag.yml"
  - ".github/workflows/build_dmg_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_appimage_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_dmg_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/runners.rs"
severity: ci
source: backfilled
---

# fix(ci): size desktop runners and alert on native build failures

[#8090](https://github.com/macro-inc/macro/pull/8090), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Run desktop AppImage on the 16 CPU, 32 GB Namespace profile with an isolated cache and DMG on a 12 CPU, 28 GB macOS runner.
- Send Macro #Alerts a bot webhook message when desktop, iOS preview, or signed Android build jobs fail or time out. The alert workflow reads finished job results without checking out source code or exposing the bot token to build runners.

## How it was found

_not recorded_

## Prevention

- `nix develop --command cargo test -p xtask_workflows` (67 passed)
- `nix develop --command cargo x workflows --check`
- `nix develop --command just check`
- `nix run nixpkgs#actionlint -- .github/workflows/alert-native-build-failures.yml .github/workflows/build_desktop_on_tag.yml`
- Queried the October 14 failed desktop run; the alert job selector returned `Build AppImage`.
- Sent a test message to the Macro Alerts webhook using the channel-scoped token; it returned HTTP 200. The webhook URL variable and token secret are configured in GitHub Actions.

## Prior art

_not recorded_
