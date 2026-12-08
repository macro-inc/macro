---
pr: 13590
title: "fix(desktop): show up to date when the update feed has no build for this platform"
date: 2026-12-04
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/observability/generated/native-update.ts"
  - "apps/web/src/observability/native-update.test.ts"
  - "apps/web/src/observability/native-update.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop/test.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/report.rs"
severity: user-facing
source: written
---

# fix(desktop): show up to date when the update feed has no build for this platform

[#13590](https://github.com/macro-inc/macro/pull/13590), merged 2026-12-04.

## Symptom

The Windows desktop app on the current release showed "Could not download the app update. Will retry automatically." in Settings → Desktop App instead of up to date, and retried every minute.

## Root cause

The `desktop-stable` feed had no `windows-x86_64` entry: Windows signing is not configured, so the tag workflow keeps the Windows installer as a workflow artifact and publishes no Windows build (by design until a signed build is tested). tauri-plugin-updater resolves the platform's download URL before it compares versions, so even an app on the feed's own version got `TargetsNotFound`, which `desktop_update/desktop.rs` treated as a failed check.

## Fix

A check whose feed lacks this platform reports a new `platform_missing` outcome, publishes the idle (up to date) status, keeps a ready or saved download, and waits for the six-hour timer instead of the retry backoff.

## How it was found

A Windows auto-update E2E on production. The release's assets and the tag run's skipped `Publish Windows installer` job, with its "Windows signing is not configured" warning, showed the missing platform; reading the pinned updater's `check()` showed why the same version still errored.

## Prevention

`desktop/test.rs` runs the real updater against a feed listing only another platform, at the same and a newer version, and with a ready update. Per-platform publishing (#13402) makes a partial feed normal, so any platform can hit this path.

## Prior art

- [#13402](https://github.com/macro-inc/macro/pull/13402): publishes each platform independently, so the feed can lack a platform; did not cover the client.
- [#11930](https://github.com/macro-inc/macro/pull/11930) / [#11924](https://github.com/macro-inc/macro/pull/11924): the newer-OS skip, the model for a check outcome that is not a failure.
- [#11929](https://github.com/macro-inc/macro/pull/11929): the failed-update state behind the "will retry" UI, which this path now stays out of.
