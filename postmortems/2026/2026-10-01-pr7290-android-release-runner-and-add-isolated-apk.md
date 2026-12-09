---
pr: 7290
title: "Fix Android release runner and add isolated APK recovery"
date: 2026-10-01
area: "unknown"
crates: []
paths:
  - ".github/workflows/release-production.yml"
  - "docs/ANDROID_DEVELOPMENT.md"
severity: internal
source: enriched
---

# Fix Android release runner and add isolated APK recovery

[#7290](https://github.com/macro-inc/macro/pull/7290), merged 2026-10-01.

## Symptom

The production Android job failed before building the APK, and the hosted runner lost communication during cleanup.

## Root cause

The pinned Tauri CLI rejected the APK arguments. The release workflow also ran Nix cache-volume teardown even though the hosted VM did not have a separate cache mount.

## Fix

`release-production.yml` selects APK-only arguments supported by the installed CLI, disables the inherited cache compiler wrapper, and preserves build logs. It removes cache teardown from the hosted runner and adds Android-only recovery for a published release tag.

## How it was found

The first production Android job reported the CLI argument error before losing the runner.

## Prevention

The workflow adds a build-log artifact step that runs even on failure in `.github/workflows/release-production.yml`.

## Prior art

None found.
