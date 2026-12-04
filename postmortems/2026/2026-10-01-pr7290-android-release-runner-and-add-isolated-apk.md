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
source: backfilled
---

# Fix Android release runner and add isolated APK recovery

[#7290](https://github.com/macro-inc/macro/pull/7290), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The first production Android job failed before building the app because the Nix-pinned Tauri CLI rejected `--apk true --aab false`. Its cleanup then invoked the cache-volume teardown action on a GitHub-hosted VM; the runner lost communication and its logs were unavailable.

This removes cache-volume teardown from the ephemeral Android runner, preserves build logs on failure, selects APK-only arguments for the installed Tauri CLI, and disables the inherited development sccache wrapper (which failed to start on the recovery runner).

The production workflow also gains an Android-only manual recovery mode for existing published releases. It checks out the selected release tag, skips all web/backend deployment jobs, and defaults to keeping the verified APK as an Actions artifact. Explicit `publish_android=true` attaches the APK and checksum to that existing release. Normal release-triggered publication still waits for successful production deployment.

Validation:

- actionlint, Bash syntax checks, `just check`, and `git diff --check` passed.
- Exercised the actual workflow build command with both Tauri APK flag formats and confirmed nested Bash does not restore the disabled compiler wrapper.
- Live recovery run confirmed web/backend jobs are skipped, the hosted runner completes normally, and build logs are preserved.
- The complete [Android recovery build](https://github.com/macro-inc/macro/actions/runs/36886562261) passed in 21m54s against the original `v2026.9.30.0` source tag. APK signature/certificate, package/version, ARM64 ABI, release mode, and alignment checks all passed; signing cleanup and runner finalization succeeded.
- Downloaded the resulting APK and independently verified its SHA-256 checksum and signature with the Android SDK.

The verified [APK](https://github.com/macro-inc/macro/releases/download/v2026.9.30.0/macro-v2026.9.30.0-android-arm64.apk) and checksum are attached to the existing `v2026.9.30.0` release. GitHub's published APK digest matches the independently checked local checksum. No production services were redeployed. Physical-device qualification has not been performed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
