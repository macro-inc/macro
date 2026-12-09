# desktop-cef

The shipped macOS desktop app on Chromium (CEF): a thin binary over
`../src-tauri` (`app_lib::run_with`) on `tauri-runtime-cef`, macOS 14+, Apple
silicon and Intel. App logic lives in `../src-tauri`; other platforms build
from `../Cargo.toml` on wry.

## Gotchas

- This is a separate Cargo workspace. Never merge its `[patch]` entries into
  `../Cargo.toml`: iOS and Android would build against the CEF Tauri fork.
- A dependency change in `../src-tauri` or a shared plugin updates both
  lockfiles and both `outputHashes` in `nix/tauri-desktop.nix`; check with
  `nix build .#checks.x86_64-linux.tauri-cargo-lockfiles`.
- Files read by `include_str!`, `include_bytes!`, `sqlx::migrate!`, or build
  scripts are listed in `nix/tauri-desktop.nix` (`cefAppSrc`/`extraFileset`);
  `checks/checks/python/native_build_inputs.py` guards it.
- `bundle.macOS.minimumSystemVersion` stays at or above the highest `minos` of
  any bundled binary, or `Validate signed DMG` fails.
- Intel builds cross-compile on Apple silicon with the Apple SDK only; never
  bundle an arm64 Nix dylib.
- The `cef` feature of `../src-tauri` compiles only here, and callbacks such
  as `on_web_content_process_terminate` differ from wry: change both.
- Alloy Chromium refuses `getDisplayMedia()`; screen sharing goes through
  `on_desktop_capture_request` and `../src-tauri/src/screen_capture.rs`.
- Keep `crash_reporter.cfg` free of `ServerURL` (dumps stay local) and keep
  `SecretStorage::Mock` so macOS never prompts for the Keychain at launch.
- Chromium here has no code that checks or asks macOS (TCC) for camera or
  microphone access (Chrome's lives in its own layer). The frontend gates `getUserMedia()` on
  `request_macos_media_access` (`../src-tauri/src/macos_media_access.rs`);
  capture that bypasses `navigator.mediaDevices` needs the same check.
- Keep `entitlements.plist` (JIT, camera, microphone), and keep
  `tauri.conf.json` aligned with `../src-tauri/tauri.conf.json`.

## Checks

- `RUSTUP_TOOLCHAIN=1.95.0 cargo check --target aarch64-apple-darwin` (needs
  `cmake` and `ninja`).
- From the repo root on macOS:
  `nix build --option sandbox false .#tauri-desktop-cef-app`.

See [README.md](README.md) for CDP debugging and codec bumps.
