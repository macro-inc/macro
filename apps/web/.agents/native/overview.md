# Native (Tauri, iOS, Android, WKWebView)

Read when web code runs inside the Tauri apps, uses a browser API, or touches `apps/web/tauri`.

The same web bundle runs in browsers, the desktop shells (macOS Chromium, Linux and Windows system webviews), and the mobile apps (iOS WKWebView, Android WebView).
Mobile apps receive new web bundles over the air (OTA), but native code reaches them only through a store release.

Pick the pattern:

- Calling or listening to native code: [Tauri IPC](tauri-ipc.md).
- Creating a Web Worker: [web workers](web-workers.md).
- Something works in Chrome and the Simulator but not on an iPhone: [WebKit pitfalls](webkit-pitfalls.md).
- The app reloaded or went blank on a device: [reload diagnostics](reload-diagnostics.md).
- Shipping a change under `apps/web/tauri`: [releases](releases.md), [release compatibility](release-compatibility.md), [release setup](release-setup.md).

## Browser floor

- `browserslist` in `apps/web/package.json` pins Safari/iOS 16.4, Chrome 111, and Firefox 128.
- The iOS app's WebKit is the device's iOS version, so the floor is real users, not just old desktop browsers.
- esbuild lowers syntax to the floor but never adds a missing API.
- ast-grep `ts-/tsx-browser-floor-apis` fails CI on an API newer than the floor.
- **DO** guard a newer API with `typeof X.y` or `X.y ?? fallback`, or use an existing helper such as `anyAbortSignal` from `@core/util/abort-signal` instead of `AbortSignal.any`.
- **DO** replace `Promise.withResolvers` with `new Promise`.
- **DON'T** register an asset-caching service worker: `public/sw.js` exists only to clear old caches and unregister itself.

```ts
import { anyAbortSignal } from '@core/util/abort-signal';

// ✅ AbortSignal.any needs Safari 17.4, above the floor
const signal = anyAbortSignal([props.signal, AbortSignal.timeout(10_000)]);
```

## What counts as native code

A change is native when it reaches the iOS binary, so it needs an App Store release before a bundle may depend on it.
The release gate and its hash use exactly these paths.

- **`apps/web/tauri`**, minus what never reaches the iOS binary:
  - Android-only paths by Tauri's naming convention: a path component `android`, `android_*`, `android.*`, or `*.android.*` (the `android_*` plugins, every `android/` directory, `android.rs`, `tauri.android.conf.json`, …);
  - `desktop-release.json`, `.helix/`, and Markdown docs;
  - desktop, macOS, Linux, and Windows-only paths.
- **A bump of the client cache wasm package version** in `crates/local_cache/cache_wasm/Cargo.toml`.
  - The apps compile the cache crates (`crates/local_cache/cache_core`, `cache-turso`, and their dependencies) natively through the GraphQL cache plugin, so a cache change reaches iOS only through the App Store.
  - The gate does not treat every cache-crate edit as native: a PR is native when it moves that version compared with the base branch on the merge ref.
  - The version is part of the native-tree hash, so a build satisfies the gate only for the version it was built with.
  - **DO** bump that version when a cache change must ship to the apps.
- The Android gate and release apply the same rule via `scripts/android-native.mjs`.
- **DO** change the hash recipe in both `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_native_tree.sh` and `scripts/ios-app-store.mjs` together, and keep the gate's change detection on the same exclusions and version comparison.

## Native commands and the floor

- `apps/web/native-commands.json` lists every command the bundle may call; keep it aligned with the Tauri handlers.
- `apps/web/min-native-build.json` holds the oldest native build (per platform) that may receive the current bundle.
- A bundle that calls a new command must either raise that floor through a release or handle `Command … not found` on older binaries ([Tauri IPC](tauri-ipc.md#call-only-commands-every-binary-has)).
- **DO** keep desktop-only Tauri permissions in `apps/web/tauri/src-tauri/capabilities/desktop.json`, never `default.json`, which trips the mobile release gates.

## Verify

- Reproduce iOS-only bugs in the iOS Simulator (`cargo tauri ios dev "iPhone 15"`) first; check device-only event and focus behavior on a physical iPhone with Safari Web Inspector (Develop → device → Macro webview).
- Strip temporary instrumentation before committing.
