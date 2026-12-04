# desktop-cef

## What it is

The shipped macOS desktop app rendered with Chromium (CEF) instead of
WKWebView: a thin binary over `../src-tauri` (`app_lib::run_with`) selecting
`tauri-runtime-cef`. Supports Apple silicon and Intel Macs on macOS 14+.

## Scope

- Owns: macOS Chromium binary, its separate Cargo workspace/lockfile,
  `tauri.conf.json`, `cef-codecs.json`, `crash_reporter.cfg`, and
  `entitlements.plist`.
- Not here: app logic (`../src-tauri`); iOS, Android, Linux, and Windows builds
  (`../Cargo.toml` on wry).

## Gotchas

- **Separate workspace:** Never merge `[patch]` entries into `../Cargo.toml` —
  that would rebuild iOS/Android against the CEF Tauri fork. Keep `../src-tauri`
  resolving `tauri` via `[patch.crates-io]` (version req, not git).
- **Dual lockfiles & Nix hashes:** Any dependency change in `../src-tauri` or a
  shared plugin must update both lockfiles (`cargo metadata --format-version 1 > /dev/null`
  here and in `..`) and both `outputHashes` vendor dirs in `nix/tauri-desktop.nix`.
  Check with `nix build .#checks.x86_64-linux.tauri-cargo-lockfiles`.
- **Compile-time files in Nix:** Files read via `include_str!`/`include_bytes!`/
  `sqlx::migrate!` or build scripts must be tracked and listed in
  `nix/tauri-desktop.nix` (`cefAppSrc` / `extraFileset`); guarded by
  `checks/checks/python/native_build_inputs.py`.
- **`minimumSystemVersion`:** Keep `bundle.macOS.minimumSystemVersion` in
  `tauri.conf.json` >= the highest `minos` (`otool -l`) of any bundled binary
  (currently 14.0 from nixpkgs Darwin libs); `Validate signed DMG` fails if lower.
- **Intel cross-compile:** Intel builds cross-compile on Apple silicon
  (`--target x86_64-apple-darwin`, Apple SDK only — never bundle an arm64 Nix
  dylib). Release tags ship Intel once `assets.x86_64.sha256` is pinned in
  `cef-codecs.json`.
- **CEF feature & fork differences:** The `cef` feature on `../src-tauri`
  compiles only here (`http://tauri.localhost`, `tauri::DynRuntime`, minidump
  reader). `on_web_content_process_terminate` takes `(webview, details)` here vs
  `(webview)` on wry — check both workspaces when changing callbacks.
- **Alloy screen capture:** Alloy Chromium refuses `getDisplayMedia()`; screen
  sharing goes through Macro's picker and `on_desktop_capture_request` in
  `src/main.rs` + `../src-tauri/src/screen_capture.rs`.
- **Privacy & keychain:** Keep `crash_reporter.cfg` free of `ServerURL` (dumps
  stay local; only signatures reach PostHog) and keep `SecretStorage::Mock` in
  `src/main.rs` so macOS never prompts for Keychain access on launch.
- **Entitlements & config:** Keep `entitlements.plist` (Chromium JIT + camera/mic,
  guarded by `plist-media-*` ast-grep rules), align `tauri.conf.json` with
  `../src-tauri/tauri.conf.json` and `tauri.macos.conf.json`, and keep the
  HTTP/WebSocket fork revision aligned with `../Cargo.toml`.

## Checks

- `RUSTUP_TOOLCHAIN=1.95.0 cargo check --target aarch64-apple-darwin` (needs
  Rust 1.95, `cmake`, `ninja`; set `CEF_PATH` for codec builds).
- macOS Nix build (from repo root): `nix build --option sandbox false .#tauri-desktop-cef-app`
  (release DMG: `.#tauri-desktop-dmg`, Intel: `-x86_64`).
- Bundling requires the `macro-cef` Tauri CLI (`just build-tauri` in `apps/web`,
  then `RUSTUP_TOOLCHAIN=1.95.0 cargo-tauri build --bundles app -c '{"build":{"beforeBuildCommand":""}}'`).

## Related

- [`README.md`](README.md) (local CDP debugging + CEF codec bumps) ·
  [`../src-tauri/README.md`](../src-tauri/README.md) (updates, cookies, crashes)
