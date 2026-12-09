---
pr: 338
title: "fix(desktop): ask macOS for camera and microphone access in the Mac app"
date: 2026-12-09
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/features/meetings/primitives/meeting-media.ts"
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "apps/web/src/lib/tauri/macos-media-access.test.ts"
  - "apps/web/src/lib/tauri/macos-media-access.ts"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/macos_media_access.rs"
  - "apps/web/tauri/src-tauri/src/macos_media_access/test.rs"
severity: user-facing
source: written
---

# fix(desktop): ask macOS for camera and microphone access in the Mac app

[#338](https://github.com/macro-inc/macro-internal/pull/338).

## Symptom

On a call in the macOS app, a user could not turn on the camera or microphone.

## Root cause

Inferred from code; the reporter's telemetry wasn't reachable and no Mac was available to reproduce. CEF's Alloy runtime doesn't run Chrome's macOS system-permission layer, the only Chromium code that checks or requests camera/microphone (TCC) access, and the app didn't either. Chromium opens the device from a sandboxed helper whatever macOS has decided, so a macOS refusal surfaces as a device error (the camera as "in use by another app") rather than a permission error, with no route back to System Settings; and the app relies on macOS prompting implicitly from that helper when the user was never asked.

## Fix

`request_macos_media_access` reads AVCaptureDevice authorization and, when macOS hasn't asked yet, requests it from the browser process. In the Mac app the frontend gates `getUserMedia` on it, so a refusal is `NotAllowedError` and the call's System Settings help appears; meeting setup copy points there too.

## How it was found

From code and the shipped bundle: v2026.12.8.1 already carried the usage strings and capture entitlements, and the runtime grants capture to the page, so the gap was the missing TCC request. The reporter's traces weren't reachable.

## Prevention

Unit tests for the `getUserMedia` gate and the status mapping; `desktop-cef/AGENTS.md` records that capture outside `navigator.mediaDevices` needs the same check.

## Prior art

- #8577 added the camera/audio-input entitlements and usage strings: necessary, not sufficient, since nothing asked macOS for access.
- #9208 (screen sharing) and #9347 (keychain prompt): CEF Alloy on macOS needs explicit native glue for what Chrome's own layer does.
- #7209: ask for the microphone before the camera; the gate keeps that order.
