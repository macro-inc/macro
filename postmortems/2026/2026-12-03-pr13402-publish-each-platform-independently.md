---
pr: 13402
title: "fix(desktop-release): publish each platform independently"
date: 2026-12-03
area: "desktop-release"
crates:
  - "web"
paths:
  - ".github/workflows/alert-native-build-failures.yml"
  - ".github/workflows/build_desktop_on_tag.yml"
  - "apps/web/scripts/desktop-release.mjs"
  - "apps/web/scripts/desktop-release.test.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "tooling/xtask/crates/xtask_workflows/checks.lock"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_appimage_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_dmg_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/desktop_windows.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/alert_native_build_failures.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/desktop_release_watch.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/publish_desktop_download_links.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/publish_desktop_updates.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/sign_desktop_updates.sh"
severity: user-facing
source: backfilled
---

# fix(desktop-release): publish each platform independently

[#13402](https://github.com/macro-inc/macro/pull/13402), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

`Build Desktop on Tag` attached installers only when both the Linux AppImage and the Apple silicon DMG built, and promoted the update feed only after the Mac QA passed. On a recent tag only the AppImage failed, and that held back the Mac and Windows releases too. The signing, manifest and download-link scripts also hard-required the `darwin-aarch64` and `linux-x86_64` entries. (MACRO-7516)

## Fix

```
build-appimage ──► publish-linux ─────────────┐
build-dmg ───────► publish-macos ─────────────┤
   └─► qa-macos ───────────────── (Mac gate) ─┤
build-dmg-x86_64 ► publish-macos-x86_64 ──────┼─► publish-release
build-windows ─► launch-windows ► publish-windows ┘   (feed + links)
```

Each installer job runs on its build's success alone (default `success()`), downloads only its own artifact by name and attaches it to the versioned release. `publish-release` waits for all of them and runs when at least one platform may join the feed: `!cancelled() && resolve-ref ok && (linux || (macos && qa) || (macos-x86_64 && qa) || windows) && tag ref`. It downloads exactly those platforms' artifacts, so the feed and the fixed-name download links cover only them; every other platform keeps its previous feed absence (installed apps stay on their version, as Intel and Windows already did) and its previous download link.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/desktop-release.test.ts`
- `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/desktop_release_watch.test.ts`

## Prior art

_not recorded_
