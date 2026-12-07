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
source: enriched
---

# fix(desktop-release): publish each platform independently

[#13402](https://github.com/macro-inc/macro/pull/13402), merged 2026-12-03.

## Symptom

A Linux AppImage build failure could hold back Mac and Windows releases from the same desktop tag.

## Root cause

The tag workflow bundled installer publication behind the Linux and Apple silicon builds, and release scripts required both platforms in their inputs.

## Fix

`build_desktop_on_tag.rs` gives each platform its own installer publication job and limits Mac QA to Mac feed promotion. Release scripts accept the available platforms, merge same-version reruns into the feed, and update only the download links they published.

## How it was found

A desktop tag saw the AppImage build fail and the other releases held back.

## Prevention

`apps/web/scripts/desktop-release.test.ts` covers partial platform manifests. `tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs` covers independent publication and feed gating.

## Prior art

- [#7830](https://github.com/macro-inc/macro/pull/7830): previously separated installer publication from updater signing.
