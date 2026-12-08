# Native (Tauri, iOS, Android, WKWebView)

Runtime traps of the native shells, Tauri IPC from the web app, the browser
floor, and native reload diagnostics. Details for FE-56 in
[architecture rules](../../../.agents/rules/web/architecture.md) and the service
worker bullet in [startup bundle rules](../../../.agents/rules/web/startup-bundle.md).
Native-side gotchas (command parity, OTA floors, capabilities, WASM):
[`tauri/AGENTS.md`](../tauri/AGENTS.md). Android builds and releases:
[Android development](../../../docs/development/android.md).

## Browser floor

- `browserslist` in `package.json` pins Safari/iOS 16.4, Chrome 111, Firefox 128.
  The iOS app's WebKit follows the device's iOS version; esbuild lowers syntax
  but never adds missing APIs.
- ast-grep `ts-/tsx-browser-floor-apis` (CI error) flags APIs newer than the
  floor. Guard with `typeof X.y` or `X.y ?? fallback`, or use a helper such as
  `anyAbortSignal` from `@core/util/abort-signal`; replace
  `Promise.withResolvers` with `new Promise`.
- Never register an asset-caching service worker (`public/sw.js` only retires old ones): see the startup bundle rule.

## Tauri IPC (FE-56)

- A command the bundle calls must exist in every binary that can receive it:
  keep `native-commands.json` aligned with the Tauri handlers, and raise the
  floor ([native releases](native-releases.md)) or handle `Command … not found`.
- An optional native feature probes the command and falls back on older
  binaries (see [optional plugins](native-releases.md#optional-native-plugins-that-do-not-raise-the-floor)).

- FE-56 covers `invoke`, `listen`, `addPluginListener`, `unregister`, and
  plugin wrappers: native resources are often gone at teardown, so the call
  rejects.
- `UnlistenFn` is typed `() => void` but returns the IPC promise. For a listener
  still pending at cleanup, await it in a named helper. From
  `src/components/app/tab-layout/close-tab-shortcut.ts`:

```ts
const unlisten = window.listen(CLOSE_TAB_EVENT, () => { /* … */ });
onCleanup(() => fireAndForget(stopListening(unlisten), SURFACE));

async function stopListening(unlisten: Promise<UnlistenFn>): Promise<void> {
  const stop = await unlisten;
  fireAndForget(stop(), SURFACE);
}
```

- A channel `onmessage` handler catches its own errors; one throw stalls every
  later message. The ast-grep rule also catches IPC chains returned from an
  `onCleanup` arrow; plain unlisten calls still need review.

## Web Workers must be lazy

- Constructing an ES module worker served over `tauri://` at module load
  deadlocks the iOS WKWebView WebContent process: the worker thread parks in
  WebKit's sync module loader and JS silently stops.
- Vite serves every worker as an ES module in dev regardless of `worker.format`
  (that applies only to `vite build`), so bundler settings can't fix dev.
- Construct on first use; for a worker-backed singleton, wrap it behind a lazy
  `Proxy`. `import W from './w?worker'` is harmless; only `new Worker()` /
  `new SharedWorker()` at module scope deadlocks (ast-grep
  `ts-/tsx-no-eager-web-worker`).

From `src/lib/core/agent-fold/client.ts`:

```ts
let worker: Worker | undefined;

function ensureWorker(): Worker {
  if (worker) return worker; // ✅ built by the first request, not on import
  const started = new Worker(workerUrl, { type: 'module' });
  // …
}
```

Symptom: HTML loads and initial JS runs, then JS stops; Safari Web Inspector
attaches but shows nothing. Runbook:

1. Reproduce in the iOS Simulator (`cargo tauri ios dev "iPhone 15"`), whose logs
   flow through macOS unified logging.
2. Stream logs (`/usr/bin/log`, since zsh's `log` builtin shadows it):
   `/usr/bin/log stream --predicate 'process == "macro"' --info --debug --style compact`
3. Find the last meaningful event before silence:
   `tail -200 <logfile> | grep -vE 'tauri:// request|tauri_protocol.rs|^\s*\\134'`.
   If the protocol handler logs `tauri://` requests, the last one is the module
   loaded at the freeze.
4. Get the WebContent PID from `[com.apple.WebKit:...] [...PID=N...]`;
   `ps -o pid,pcpu,comm -p <pid>` at `0.0%` CPU while alive means deadlock.
5. `sample <webcontent_pid> 3 -file /tmp/sample.txt`; look for `WebCore: Worker`
   threads in `WorkerOrWorkletScriptController::loadModuleSynchronously →
   WorkerDedicatedRunLoop::runInMode → Condition::waitUntilUnchecked`.
6. Match the last `*-worker.js?worker_file&type=module` request to its
   construction site and make it lazy.

Ignore downstream noise: `NSKeyedArchiver` main-thread fault, IPC throttling
warnings, bundle updater failing on `localhost:3001`.

## Editor overlays cancel `pointerdown` and `mousedown`

- On a physical iPhone, WKWebView still synthesizes `mousedown`/`mouseup` for a
  tap whose `pointerdown` was cancelled (Chrome and the Simulator don't). The
  synthetic `mousedown` moves focus to the nearest focusable ancestor (a
  `<button>` isn't mouse-focusable on iOS, so a `tabindex` container), blurring
  the `contenteditable`, dismissing the keyboard, and closing focus-keyed
  popups while the DOM selection survives.
- Overlays that must not steal focus (toolbars, popups, paging chevrons) cancel
  both on the container root, so dividers and gaps are covered.

From `src/features/block-md/component/TouchSelectionToolbar.tsx`:

```tsx
const keepEditorFocus = (event: Event) => event.preventDefault();

return (
  <div
    class="relative flex touch-pan-y flex-row items-center"
    onPointerDown={keepEditorFocus}
    onMouseDown={keepEditorFocus} // ✅ pointerdown alone loses focus on device
  >
```

Runbook:

1. Treat a deterministic device-only failure as an event-model difference, not
   tap precision.
2. Add a temporary bubble-phase `window` listener logging `touchstart`,
   `touchend`, `pointerdown`, `pointerup`, `mousedown`, `mouseup`, `click`,
   `focusin`, `focusout`, `selectionchange` with `target`, `defaultPrevented`,
   `relatedTarget`, `document.activeElement` (prefixed for console filtering);
   log `new Error().stack` in the close setter.
3. Reproduce on a device with Safari Web Inspector (Develop → device → Macro
   webview). A `mousedown` after a `pointerdown` with `defaultPrevented: true`,
   then `focusout` into a container, confirms it.
4. Strip the instrumentation before committing.

## Keep `<input type="file">` attached

- WebKit drops a picker's result if it garbage-collects the input that opened
  it, and nothing keeps a detached `document.createElement('input')` alive while
  iOS photo/file pickers stay open.
- Keep the input in the document until `change` or `cancel`, as `fileSelector`
  (`src/lib/core/directive/fileSelector.ts`) does.
- Verify in the iOS Simulator: trigger `Heap.gc` over Web Inspector while the
  picker is open.

## Stream callbacks never reach their stream

- WebKit never collects a `ReadableStream`/`TransformStream` whose `start`,
  `pull`, `cancel`, or `flush` callback can reach it, including through a shared
  closure scope in the enclosing function, and leaks everything that scope
  reaches (e.g. a whole `Response`). Chromium and Node collect it, so unit tests
  miss this.
- Build stream callbacks in a separate helper that receives only the values
  they need: never the stream, its `Response`, or a closure holding either.
  Caller `AbortSignal` listeners must not close over the `Response` either.
- Keep `patches/@tauri-apps%2Fplugin-http@*.patch` when upgrading
  `@tauri-apps/plugin-http`.
- Verify in the iOS Simulator on the **built** bundle (minifier inlining can
  re-merge scopes): watch a callback-only object with `FinalizationRegistry`,
  drop references, `Heap.gc` via Web Inspector. Don't watch the stream itself:
  the wrapper can be collected while a `Response` built from it stays live, so
  the registry fires too early.

## Native reload diagnostics

Native buffers, reload markers, termination counters, and the binary-release
requirements:
[diagnosing unexpected WebView reloads](../tauri/src-tauri/README.md#diagnosing-unexpected-webview-reloads).
The frontend half is `src/observability/document-lifecycle.ts` and
`native-lifecycle.ts`:

- One content-free document checkpoint in session storage (works on older
  binaries too), updated at startup, router commits, visibility changes,
  `pagehide`, and same-document bfcache restore; no polling, no native IPC.
- The next startup reports it as `previous_document_*`: last visibility,
  `pagehide_observed` and its `persisted` bit, and navigation counts (commits,
  panes, history entries, saved entry states). Commits in one JS turn coalesce
  after pane cleanup; they are not click counts.
- Opening a PDF records `previous_document_last_pdf_bytes`, `_pages`, and
  `_opened_at_ms` (the same sizes go to PostHog as `pdf_opened`). No routes,
  result rows, entry IDs, or file names are stored in the checkpoint; on new
  binaries `previous_document_last_*` route and entity type come from native
  breadcrumbs.
- Missing, malformed, future, or over-24-hour-old checkpoints report unavailable
  coverage. Logout clears it and stops its listeners. A document that lost
  ownership can't overwrite its successor; if it resumes from bfcache it
  invalidates the checkpoint so the next startup reports unknown.

Reading them:

- These are last-observed signals: missing `pagehide` supports an abrupt exit
  but doesn't prove a crash; `persisted` is bfcache intent, not proof of a
  restore. Counts can show growing retained navigation state but don't measure
  WebContent memory.
- Compare native launch ID, termination counter, reload request/dispatch
  markers, and recovered heartbeat/lifecycle events. Same launch ID with a larger
  termination counter confirms WebContent recovery. A launch ID change alone
  can't tell a crash, an OS kill, or a user relaunch apart. A memory warning
  supports pressure but doesn't name the kill reason.
- For the OS reason, get the incident's iPhone Analytics Data (Settings →
  Privacy & Security → Analytics & Improvements → Analytics Data): a
  `com.apple.WebKit.WebContent-…` crash report, or a `JetsamEvent-…` listing
  `com.apple.WebKit.WebContent` as killed, near the termination time. macOS:
  Console → Crash Reports.
- WebContent is a separate process: the host app's memory footprint is not the
  renderer's.

## Releases

Shipping native changes, the OTA floor, and the `ios-update` /
`skip-ios-update` labels: [native releases](native-releases.md).
