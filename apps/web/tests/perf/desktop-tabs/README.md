# Desktop tabs benchmark

Measures what background desktop tabs cost: six tabs open (two busy channels,
two agent sessions streaming replies, a large doc a collaborator edits, a quiet doc),
in Chromium (what the macOS app's CEF runs), against a local stack with
real data. One command builds the app under test, seeds fresh data, runs every
phase three times and writes `results.json` and `summary.md`.

## Run it

```bash
# Once: a local stack serving a built frontend (from a checkout that has this harness).
nix develop --command just run_local --static-frontend --no-doppler --instance tabs-bench

# Each run, from apps/web of that checkout:
nix develop --command bun tests/perf/desktop-tabs/run.ts --instance tabs-bench \
  --app-dir <worktree>/apps/web --label <name> --out <dir>
```

- `--app-dir` is the app under test (default: this checkout's `apps/web`). It
  may be any worktree with `node_modules` installed (`bun install
  --frozen-lockfile` at its root). Before building, the run generates that
  app's wasm packages with `bun run dev:prepare` (as the stack does; a
  no-op when they're current): they are gitignored, and a bundle built
  without them loads but its agent sessions fail. If that step fails, the run
  stops. Only its frontend is built and measured;
  the backend, data and load come from the stack, so two branches compare
  on the identical scenario.
- `--out` defaults to `tests/perf/desktop-tabs/results/<time>-<label>/`
  (gitignored).
- Options: `--repeats 3`, `--phase-seconds 60`, `--switch-cycles 20`,
  `--memory-max 6G`, `--chromium <path>` (default: Nix `chromium`),
  `--skip-build` (measure the bundle already staged), `--stack-repo <checkout>`
  (where the stack was started; default this one).
- Compare two runs: `bun tests/perf/desktop-tabs/compare.ts <a>/results.json <b>/results.json`.
- The stack keeps serving the last measured bundle. `just run_local rebuild
  --frontend --instance tabs-bench` puts its own back.

A run takes about 25 minutes. The stack needs no model keys: with no Gemini
key it runs `crates/testing/model_emulator`, which streams the scripted long
replies (`"stream"` pacing).

## What it does

1. **Build.** Runs `bun run dev:prepare` in `--app-dir`, then builds it the
   way the stack builds its static frontend, with `vite.bench.config.ts`: the app's own config plus one
   transform that makes `desktopTabsSupported()` and `hasOverlayTitleBar()`
   return `true`, so tabs and the title-bar tab strip run in a plain browser
   without faking Tauri (which would reroute every request through the
   native HTTP plugin). `VITE_ENABLE_DESKTOP_TABS=true` turns the flag on. If
   either function changes shape, the build fails and says so. The bundle
   replaces the stack's staged frontend.
2. **Seed** (`scenario.ts`), with fresh users per run so nothing from an
   earlier run shows up: two private channels with 600 history messages each,
   two agent sessions (the app's AI conversations) that open on one long
   reply, a 2,500-paragraph doc shared with the second user, a short quiet
   doc, and two extra docs for the memory growth step.
3. **Background load**, running through every phase: the second user posts
   2 messages/s into each channel; each agent session gets a new prompt every
   30 s whose ~6,000-character reply streams for ~12 s (offset, so one
   session is usually streaming); the second user rewrites a paragraph of the large doc
   every 3 s (whole-document markdown write, applied through the sync
   service, so the open doc receives it live).
4. **Chromium** (Nix, headless) runs inside a `systemd-run --user --scope -p
   MemoryMax=6G` scope (shared with the harness process) and
   `tests/view-parity/isolated-network.sh`, so host network changes don't
   abort requests and the pid namespace holds only the measured browser.
   The app restores six saved tabs (written to its saved-tabs storage before
   load), and the harness switches through all of them once so each is
   mounted.
5. **Memory growth** (separate page): 8 saved tabs, switched to one by one;
   after each, a forced GC, then JS heap, renderer and total PSS, DOM nodes.
6. **Phases**, each repeated `--repeats` times, interleaved (A, B, B, C, then
   again) so machine load drifts hit all phases alike; the summary shows the
   median:
   - **A background idle**: the quiet doc is active, untouched, 60 s.
   - **B typing**: typing ~7 keys/s into the quiet doc, 60 s.
   - **B scrolling**: wheel-scrolling the active busy channel, 60 s.
   - **C switching**: Ctrl/Cmd+1..6 round the six tabs, 20 cycles.

## Where the CPU goes (`--diagnose`)

`--diagnose full,no-frame-probe,quiet-only,no-load,quiet-no-load` runs phase
A once per listed variant instead of the benchmark, each on a fresh page:
`full` (six tabs, load on), `no-frame-probe` (the probe's rAF loop off),
`quiet-only` (only the quiet doc tab), `no-load` (six tabs, load stopped),
`quiet-no-load`. For each it records per-thread CPU over `--phase-seconds`
(`/proc/<pid>/task`, grouped by thread name), CDP script and task time, then
a `--trace-seconds` (default 20) trace of every process (V8 CPU profiler,
devtools.timeline, cc, gpu) summarised per thread: task CPU, self time by
event, `FunctionCall` time by callee, top-level microtask time, and JS time
by function, named through the bundle's source maps. Output:
`diagnosis.md`, `diagnosis.json`, and `trace-full.json` (Perfetto). V8's
sampling adds about 1 s per 20 s on the main thread
(`V8.InvokeApiInterruptCallbacks`), charged to whatever JS is running: read
the trace for proportions and `/proc` for totals. CDP `ScriptDuration` counts
only JS a task calls, not top-level microtask checkpoints, where most of the
app's reactive work runs.

## Metrics

Per phase (`results.json` has every repeat; `summary.md` the medians):

- CPU seconds per Chromium process type (renderer, GPU, browser, utility),
  from `/proc/<pid>/stat`. The machine is shared: compare CPU seconds, not
  wall-clock. Load averages are recorded at start and end.
- RSS and PSS per process type and total (`/proc`), and the scope's cgroup
  `memory.current` (includes the harness).
- JS heap (CDP `Performance.getMetrics`) at the phase's end, and after a
  forced GC.
- Deltas of CDP `ScriptDuration`, `LayoutDuration`, `RecalcStyleDuration`,
  `TaskDuration`.
- Long tasks (count and total ms), animation frames (FPS, dropped frames,
  longest gap) and DOM node count, from `probe.js`, injected before the app.
- Switch latency (phase C): from the keydown's event timestamp to the first
  frame painted after text unique to the target tab (`bench-marker-*` in its
  content) is visible: rendered, in the viewport and not inert. It doesn't
  depend on the app's DOM structure, so it measures parked and remounted
  tabs alike. The app's `tabs.switch` span ends when the switch commits,
  before paint, so it isn't used.

## Limits

- Headless Chromium on Linux, not CEF on macOS: absolute numbers differ from
  the app; compare runs with each other.
- The collaborator's edits are whole-document markdown writes, not
  keystroke-level sync.
- Phases run back to back on one page, and the load keeps adding messages
  and replies, so later repeats see more content; the order is the same on
  every run.
