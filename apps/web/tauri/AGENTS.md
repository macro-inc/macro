# apps/web/tauri

Tauri native wrapper (`src-tauri/` for iOS, Android, Linux, Windows, macOS
backend; `desktop-cef/` for shipped macOS Chromium; native plugins).

## Gotchas

- **Command parity & OTA floors:** Keep `native-commands.json` aligned with
  Tauri handlers — raise `min-native-build.json` or handle
  `Command … not found` for older native binaries.
- **Desktop capabilities & drag-drop:** Keep desktop-only Tauri permissions in
  `src-tauri/capabilities/desktop.json`, never `default.json` (which trips
  mobile native release gates). Keep `dragDropEnabled: false` in wry
  macOS/Windows configs (`desktop-cef` enables it).
- **WASM & web-hosted media:** Register new `src/lib/core/build-*-wasm`
  packages in `nix/tauri-desktop.nix` `coreWasmPackages`. Route video imports
  through `webHostedUrl` (`dist/web-hosted/` is stripped from native bundles;
  pinned by `scripts/web-hosted.test.ts`).

## Checks

- Native cache plugin tests (Linux, from repo root):
  `nix develop .#tauri-linux --command cargo test --manifest-path apps/web/tauri/Cargo.toml -p graphql_cache_plugin`

## Related

- [`src-tauri/README.md`](src-tauri/README.md) · [`desktop-cef/AGENTS.md`](desktop-cef/AGENTS.md)
- [`../docs/ios-releases.md`](../docs/ios-releases.md) · [`../docs/ios-webkit-gotchas.md`](../docs/ios-webkit-gotchas.md)
