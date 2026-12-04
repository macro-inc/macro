# iOS and WKWebView gotchas

Non-obvious WebKit / WKWebView runtime traps that pass in Chrome and often in
the iOS Simulator, with rules and diagnostic runbooks.

## 1. Web Workers must be lazy

On iOS WKWebView, eagerly constructing an ES module Web Worker
(`new Worker(url, { type: 'module' })`) whose script is served via the
`tauri://` custom URL scheme **deadlocks the WebContent process**. The worker
thread parks in WebKit's sync module loader waiting for an IPC response that
never wakes it; JS execution silently stops.

Vite serves all workers as ES modules in dev mode regardless of `worker.format`
(which applies only to `vite build`), so bundler settings cannot fix dev mode.

**Rule:** never call `new Worker(...)` (directly or via `?worker` default
import) at module-load time in code that runs on iOS; construct workers on first
use (for worker-backed singletons, wrap behind a lazy `Proxy`). The `import Worker from './w?worker'` import itself is harmless — only
`new Worker()` triggers the deadlock. Module-scope `new Worker(...)` and
`new SharedWorker(...)` calls in `apps/web/src/` are enforced in CI by the
`ts-no-eager-web-worker` and `tsx-no-eager-web-worker` ast-grep rules.

**Symptom:** app loads HTML and runs initial JS, then JS silently stops. Safari
Web Inspector attaches but shows nothing.

**Diagnostic runbook:**

1. Reproduce on the iOS Simulator (`cargo tauri ios dev "iPhone 15"`), whose
   logs flow through macOS unified logging.
2. Stream the app's logs (use `/usr/bin/log` so zsh's `log` builtin does not
   shadow it):
   ```sh
   /usr/bin/log stream --predicate 'process == "macro"' --info --debug --style compact
   ```
3. Find the last meaningful event before silence:
   ```sh
   tail -200 <logfile> | grep -vE 'tauri:// request|tauri_protocol.rs|^\s*\\134'
   ```
   If you logged `tauri://` requests in the protocol handler, the last request
   is the module loaded when it froze.
4. Confirm WebContent is parked (not spinning): get its PID from
   `[com.apple.WebKit:...] [...PID=N...]` and run `ps -o pid,pcpu,comm -p <pid>`
   (`0.0%` CPU + alive = deadlock).
5. Sample the WebContent process:
   ```sh
   sample <webcontent_pid> 3 -file /tmp/sample.txt
   ```
   Look for `WebCore: Worker` threads stuck in
   `WorkerOrWorkletScriptController::loadModuleSynchronously → WorkerDedicatedRunLoop::runInMode → Condition::waitUntilUnchecked`.
6. Match the last `*-worker.js?worker_file&type=module` request to its
   construction site and make construction lazy.

Ignore noisy downstream log lines (`NSKeyedArchiver` main-thread fault, IPC
throttling warnings, bundle updater failed `localhost:3001`).

## 2. Device taps fire `mousedown` after `pointerdown.preventDefault()`

On a physical iPhone, WKWebView still synthesizes compatibility
`mousedown`/`mouseup` for a tap whose `pointerdown` was cancelled (Chrome and
the iOS Simulator drop them). Synthetic `mousedown` moves focus to the nearest
focusable ancestor (a `<button>` is not mouse-focusable on iOS, so focus jumps
to a container with `tabindex`), firing `focusout` on a focused
`contenteditable`, dismissing the software keyboard, and closing focus-keyed
editor popups while the DOM selection survives.

**Rule:** editor overlay UI that must not steal focus (toolbars, popups, paging
chevrons) must cancel both `pointerdown` and `mousedown` on the container root
(so dividers and gaps are covered too). See `keepEditorFocus` in
`src/features/block-md/component/TouchSelectionToolbar.tsx`.

**Diagnostic runbook:**

1. Treat deterministic device-only failures as event-model differences, not tap
   precision.
2. Add a temporary bubble-phase `window` listener logging `touchstart`,
   `touchend`, `pointerdown`, `pointerup`, `mousedown`, `mouseup`, `click`,
   `focusin`, `focusout`, and `selectionchange` with `target`,
   `defaultPrevented`, `relatedTarget`, and `document.activeElement` (prefixed
   for console filtering), and log `new Error().stack` in the close setter.
3. Reproduce on a physical device with Safari Web Inspector attached (Develop →
   device → Macro webview). A `mousedown` arriving after `pointerdown` with
   `defaultPrevented: true`, followed by `focusout` into a container, confirms
   this bug.
4. Strip the temporary instrumentation before committing.

## 3. Detached `<input type="file">` loses its picker result

WebKit drops a file picker's result if it garbage-collects the `<input type="file">`
that opened it, and nothing keeps an unattached `document.createElement('input')`
alive while iOS photo/file pickers stay open.

**Rule:** keep the file input attached to the document until `change` or
`cancel`, as `fileSelector` does. Verify in the iOS Simulator by triggering
`Heap.gc` over Web Inspector while the picker is open.

## 4. WebKit never collects a stream its own callbacks can reach

In WebKit, a `ReadableStream` or `TransformStream` whose `start`, `pull`,
`cancel`, or `flush` callback can reach the stream (including via any shared
closure scope in the enclosing function) is never garbage-collected, leaking
everything reachable from that scope (e.g., an entire `Response`). Chromium
collects it. The stream wrapper can still be collected while a `Response` built
from it remains live, so a `FinalizationRegistry` on the stream fires too early;
watch an object only the callbacks retain.

**Rule:** construct stream callbacks in a separate helper function that receives
only the values they need — never referencing the stream, its `Response`, or a
closure holding either. Keep the `@tauri-apps/plugin-http` patch under
`patches/` when upgrading that package, and ensure caller `AbortSignal`
listeners do not close over the `Response`.

**How to verify:** Node collects like Chromium, so unit tests miss this. In the
iOS Simulator webview, watch a callback-only object with `FinalizationRegistry`,
drop references, trigger `Heap.gc` via Web Inspector, and verify collection on
the **built** bundle (minifier inlining can re-merge scopes).
