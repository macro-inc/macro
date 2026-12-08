# Web Workers

Read when creating a `Worker` or `SharedWorker`, or when the iOS app freezes after its first JavaScript runs.

Constructing an ES module worker served over `tauri://` at module load deadlocks the iOS WKWebView WebContent process: the worker thread parks in WebKit's synchronous module loader and JavaScript silently stops.

## Construct workers on first use

- **DO** build the worker inside the first function that needs it, and keep it in a module-level variable after that.
- **DO** put a worker-backed singleton behind a lazy `Proxy` (or a getter) so importing it constructs nothing.
- **DON'T** call `new Worker()` or `new SharedWorker()` at module scope (ast-grep `ts-/tsx-no-eager-web-worker`).
- Importing the worker module (`import W from './w?worker'` or `'./w.worker.ts?worker&url'`) is harmless; only construction deadlocks.
- **DON'T** try to fix this with bundler settings: Vite serves every worker as an ES module in dev whatever `worker.format` says (that option applies only to `vite build`).

```ts
import workerUrl from './fold.worker.ts?worker&url';

let worker: Worker | undefined;

function ensureWorker(): Worker {
  if (worker) return worker; // ✅ built by the first request, not on import
  const started = new Worker(workerUrl, { type: 'module' });
  // …
  worker = started;
  return started;
}
```

```ts
// ❌ runs on import: freezes the iOS app
const worker = new Worker(workerUrl, { type: 'module' });
```

## Diagnose a frozen iOS app

Symptom: the HTML loads and initial JavaScript runs, then JavaScript stops; Safari Web Inspector attaches but shows nothing.

1. Reproduce in the iOS Simulator (`cargo tauri ios dev "iPhone 15"`), whose logs flow through macOS unified logging.
2. Stream logs with the full path, since zsh's `log` builtin shadows the binary:

   ```bash
   /usr/bin/log stream --predicate 'process == "macro"' --info --debug --style compact
   ```

3. Find the last meaningful event before the silence:

   ```bash
   tail -200 <logfile> | grep -vE 'tauri:// request|tauri_protocol.rs|^\s*\\134'
   ```

   If the protocol handler logs `tauri://` requests, the last one is the module that was loading at the freeze.
4. Get the WebContent PID from a `[com.apple.WebKit:...] [...PID=N...]` line; `ps -o pid,pcpu,comm -p <pid>` showing `0.0%` CPU while the process is alive means a deadlock.
5. Sample it with `sample <webcontent_pid> 3 -file /tmp/sample.txt` and look for `WebCore: Worker` threads in `WorkerOrWorkletScriptController::loadModuleSynchronously → WorkerDedicatedRunLoop::runInMode → Condition::waitUntilUnchecked`.
6. Match the last `*-worker.js?worker_file&type=module` request to its construction site and make it lazy.

Ignore downstream noise: the `NSKeyedArchiver` main-thread fault, IPC throttling warnings, and the bundle updater failing on `localhost:3001`.
