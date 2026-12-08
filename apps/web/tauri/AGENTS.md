# apps/web/tauri

Tauri native shells: `src-tauri/` (iOS, Android, Linux, Windows, and the wry
macOS backend), `desktop-cef/` (the shipped macOS Chromium app), and native
plugins.

## Gotchas

- Keep `../native-commands.json` aligned with the Tauri handlers; raise
  `../min-native-build.json` or handle `Command … not found` for older
  binaries ([Tauri IPC](../.agents/native/tauri-ipc.md)).
- Desktop-only permissions go in `src-tauri/capabilities/desktop.json`, never
  `default.json` (which trips the mobile native release gates).
- Keep `dragDropEnabled: false` in the wry macOS and Windows configs;
  `desktop-cef` enables it.
- Register each new `just build-*-wasm` package in `nix/tauri-desktop.nix`
  `coreWasmPackages`, or the desktop bundle can't open that file type.
- Route video imports through `webHostedUrl`: `dist/web-hosted/` is stripped
  from native bundles (pinned by `../scripts/web-hosted.test.ts`).

## Checks

- Plugin tests on Linux, from the repo root: `nix develop .#tauri-linux
  --command cargo test --manifest-path apps/web/tauri/Cargo.toml -p <crate>`

## Related

- [`src-tauri/README.md`](src-tauri/README.md) ·
  [`desktop-cef/AGENTS.md`](desktop-cef/AGENTS.md)
- [Native gotchas](../.agents/native/overview.md) ·
  [native releases](../.agents/native/releases.md)
