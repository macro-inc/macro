# Reload diagnostics

Read when investigating why a native app reloaded, went blank, or lost its WebView, or when adding code that reloads the app or records lifecycle diagnostics.

Two layers record evidence: a frontend checkpoint in session storage that works on every binary, and native counters and an event buffer that only newer binaries have.
Each startup reports both on `native_webview_started` (PostHog) and the `native.webview.start` span.

## Reload and hold through the helpers

- **DO** reload with `reloadApp(reason)` from `@app/observability/reload`; it stores a one-shot marker and asks native to record the request before reloading.
- Reasons are `cache_replaced_automatic`, `update_accepted`, `failed_load_recovery`, `user_recovery`, and `logout`.
- **DON'T** call `location.reload()` directly: the next startup can't tell why it happened.
- **DO** wrap work an automatic update reload would cut off (a call, an upload, a native sign-in sheet) in `holdAutomaticReload()` from `@core/util/reloadForNewerBuild`, and call the returned release when it ends.
- **DO** use `createAutomaticReloadHold(active)` for unsaved work that lives as long as a component.

```ts
const release = holdAutomaticReload();
try {
  await signInWithNativeSheet();
} finally {
  release(); // ✅ the pending bundle applies at the next hide or foreground
}
```

## The frontend checkpoint

- One content-free checkpoint in session storage, updated at startup, router commits, visibility changes, `pagehide`, and same-document bfcache restore; no polling and no native IPC.
- The next startup reports it as `previous_document_*`: last visibility, `pagehide_observed` and its `persisted` bit, and navigation counts (commits, panes, history entries, saved entry states).
- Commits in one JavaScript turn coalesce after pane cleanup, so they are not click counts.
- Opening a PDF records `previous_document_last_pdf_bytes`, `_pages`, and `_opened_at_ms`; the same sizes go to PostHog as `pdf_opened`.
- **DON'T** store routes, result rows, entry IDs, or file names in the checkpoint.
- Missing, malformed, future, or over-24-hour-old checkpoints report unavailable coverage.
- Logout clears the checkpoint and stops its listeners.
- A document that lost ownership can't overwrite its successor; if it resumes from bfcache it invalidates the checkpoint, so the next startup reports unknown.

## Native evidence (newer binaries)

- Native keeps WebContent termination counts and timestamps (iOS and macOS) and bundle-update reload dispatch counts across WebView replacements, compared within one native launch ID.
- Native keeps a buffer of 128 events (foreground and background, WebContent termination, iOS memory warnings, visibility and connectivity, reload requests, pane navigations) plus the latest frontend heartbeat; after a replacement, the new document reports them as `native_diagnostic_recovered`.
- On new binaries `previous_document_last_route`, `_from_route`, `_entity_type`, `_navigation_cause`, `_navigation_at_ms`, and `_memory_warning_at_ms` come from that buffer, never from the checkpoint.
- `native_bundle_startup_selection` (`saved_ota`, `completed_download`, `embedded`) and `native_bundle_startup_rejection` (for example `files_missing`) say which bundle a launch started on and why a saved one was refused.
- Missing native fields mean an older binary: unknown, not zero.
- **DO** record native diagnostics only at document and native lifecycle boundaries and pane navigation, with code-defined names; never message text, URLs, or content IDs.
- **DON'T** send a diagnostic per UI mount or streamed text change.
- A rejected diagnostic command disables diagnostics for the document, so drop a value native would reject before sending it.
- After changing the wire contract, regenerate its types from the repository root:

```bash
UPDATE_NATIVE_DIAGNOSTIC_TYPES=1 cargo test --manifest-path apps/web/tauri/Cargo.toml --locked -p app -p macro_bundle_updater_plugin --lib --no-default-features diagnostic_wire_types
```

Native history and memory warnings need a rebuilt app but do not raise the native floor ([release compatibility](release-compatibility.md#optional-native-plugins-that-do-not-raise-the-floor)).

## Read the signals

- These are last-observed signals: a missing `pagehide` supports an abrupt exit but doesn't prove a crash.
- `persisted` is bfcache intent, not proof of a restore.
- Navigation counts can show growing retained state but don't measure WebContent memory.
- Compare the native launch ID, the termination counter, reload request and dispatch markers, and recovered heartbeat and lifecycle events.
- The same launch ID with a larger termination counter confirms WebContent recovery.
- A changed launch ID alone can't tell a crash, an OS kill, or a user relaunch apart.
- A memory warning supports memory pressure but doesn't name the kill reason, and no warning doesn't rule it out.
- A reload dispatch proves intent, not that the JavaScript reload completed.
- WebContent is a separate process: the host app's memory footprint is not the renderer's.

## Find the OS reason

- iPhone: Settings → Privacy & Security → Analytics & Improvements → Analytics Data, near the termination time.
- Look for a `com.apple.WebKit.WebContent-…` crash report, or a `JetsamEvent-…` that lists `com.apple.WebKit.WebContent` as killed.
- macOS: Console → Crash Reports.
