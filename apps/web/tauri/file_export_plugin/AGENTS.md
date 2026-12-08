# iOS file exports

## What it is

Optional iOS bridge the shared file download controls use to open UIKit's
save picker or share sheet after loading authenticated file bytes.

## Scope

- Owns bounded temporary-file staging and the native chooser lifecycle. It
  receives bytes the web service clients already authorized, never arbitrary
  paths.
- `ios/Sources/FileExportPlugin.swift`: serial staging queue and main-thread
  picker; every completion and cancellation path settles once.
- `src/lib/core/mobile/nativeFileExport.ts` (from `apps/web`) sends 256 KiB
  chunks, checks cancellation, and discards staging in `finally`.

## Gotchas

- `available` is an optional capability probe: older binaries reject it and
  keep Web Share. Keep that fallback until the native floor is raised
  ([optional plugins](../../.agents/native/release-compatibility.md#optional-native-plugins-that-do-not-raise-the-floor));
  bridge-only changes use `skip-ios-update`.
- Each export caps at 500 MB and four staged transfers, as on Android. Shared
  files survive 24 hours for asynchronous recipients; other finished staging
  is removed. Incomplete transfers expire after five idle minutes on the next
  export, so WebContent reloads can't exhaust the staging slots.

## Checks

- Rust registration only, from the repo root: `nix develop .#tauri-linux
  --command cargo test --manifest-path apps/web/tauri/Cargo.toml -p
  tauri-plugin-file-export`.
- From `apps/web`: `bun run test src/lib/core/mobile/iosFiles.test.ts
  src/lib/core/util/createFileDownload.test.ts`.
- On an iOS build: save, share, cancel, background/foreground, iPad popovers.
