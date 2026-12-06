# Presentation editor browser fixture

This entry mounts the real `PptxEditor` with the wasm engine in its module
worker, over decks from `crates/pptx_engine/tests/corpus`. It loads no
authentication, document storage, or product routes: saves are kept in memory
and exposed to tests. It verifies the editor and engine integration, not
storage or permissions.

From `apps/web` (build the engine first with `just ensure-pptx-engine-wasm`):

```sh
bunx vite --config src/features/block-pptx/browser-test/vite.config.ts
```

Open `http://127.0.0.1:3018/?deck=generated/kitchen-sink-financial.pptx`
(`PPTX_BROWSER_PORT` picks another port, for the server and the tests). The
header switches between corpus decks or opens a local `.pptx`. Query
parameters: `readonly` for a viewer, `autosave=<ms>` (`0` saves only on
demand). Test-only `window.pptxFixture`:

- `saved()` / `saves()`: bytes and count of saves;
- `engine()`: the open `PresentationEngine` (outline, render, apply…);
- `errors()` / `notices()`: messages the editor reported;
- `externalEdit(ops)`: applies `EditOp`s to the stored copy with a second
  engine instance and announces the change, as an AI `EditPresentation` call
  does in the app.

Run the browser regressions from `apps/web`; the recipe builds the engine and
the sync Worker first when their sources changed, and the configuration starts
or reuses the fixture. Arguments pass through to Playwright:

```sh
just test-pptx-browser            # or: just test-pptx-browser pptx-ribbon --headed
```

They cover rendering (thumbnails, native charts, real-world decks), typing
with undo and autosave, selecting text by click, double-click, triple-click,
drag, Shift and Ctrl+A (`pptx-text-selection.browser.e2e.ts`), dragging and
resizing, inserting text boxes, adding
and deleting slides, reloading after an outside edit with and without unsaved
local changes, and read-only viewing. `pptx-ribbon-layout.browser.e2e.ts`
opens every ribbon tab, contextual ones included, at the widths of a 1440px
window at 100%, 140% and 200% zoom and a narrow split, and fails on a caption
spilling out of its button, an icon drawn 0px wide, overlapping controls, or a
control cut off at the row's start; it also checks that groups drop their
captions to icons, rightmost first, when a tab doesn't fit. The real-world
decks (`corpus/wild/`) are in Git LFS: run `git lfs pull` if they open as an
invalid zip archive. Set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH`
when the bundled browser is not installed. Failure traces and screenshots stay
in the ignored `test-results/` folder.

## Collaboration

`collaboration.browser.e2e.ts` opens several people (each on its own
`<name>.localhost` origin) on one deck over the real sync service: the
compiled Rust sync Worker in Miniflare (`sync-server.ts`), which
`just ensure-sync-worker` (run by `just test-pptx-browser`) builds into
`services/sync_service/build`.

It covers live edits and selections, concurrent edits to one slide, slides
added at the same time, undo of only your own change, and a late joiner. With
`document`, `user`, `worker`, `socket`, and `token` query parameters the
fixture is one collaborator (`collab-fixture.tsx`); `window.pptxFixture.collab`
exposes the connection status, peers, and shared entries.

## In CI

`Main Tests` runs the suite (`Presentation Browser Tests` in
`web-app-tests.yml`) after a push to `main` that changes the editor, the
engine crate or its web wrapper, the sync Worker or the collaboration package
(`pptx_changed` in `tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs`),
and nightly. Pull request CI doesn't run it: run `just test-pptx-browser`
before merging a change to any of those. The job reuses the engine wasm and
the Worker from its cache volume (`scripts/cached-wasm-build.sh`), so it
compiles them only when their inputs changed, and pulls only the `wild/` decks
from LFS. A failing run keeps the failed tests' traces and screenshots as the
`pptx-browser-test-results` artifact.
