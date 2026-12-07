# Presentation editor browser fixture

This entry mounts the real `PptxEditor` with the wasm engine in its module
worker, over decks from `crates/engines/pptx/pptx_engine/tests/corpus`. It loads no
authentication, document storage, or product routes: saves are kept in memory
and exposed to tests. It verifies the editor and engine integration, not
storage or permissions.

From `apps/web` (build the engine first with `just ensure-pptx-engine-wasm`):
it rebuilds when the engine's sources, `Cargo.lock`, toolchain or build flags
differ from what the wasm was built from, by content (`input-key.txt` beside
the wasm), and the suite refuses to start against a wasm built from anything
else (`wasm-check.ts`).

```sh
bunx vite --config src/features/block-pptx/browser-test/vite.config.ts
```

Open `http://127.0.0.1:3018/?deck=generated/kitchen-sink-financial.pptx`
(`PPTX_BROWSER_PORT` picks another port, for the server and the tests). The
header switches between corpus decks or opens a local `.pptx`. Query
parameters: `readonly` for a viewer, `autosave=<ms>` (`0` saves only on
demand), `collab` to open the deck over a local Loro document with the app's
collaborative engine and undo history (no sync service; `collab=2` shares
slide text as rich text, format 2, and `pptxFixture.remoteInsert` types in
it as another person would), `theme=<name>`
(`Macro Light`, `Macro Dark`) to draw in a theme, `googleFonts` to download
the fonts the deck names (and picked ones) from Google Fonts, as the app does
(off by default so the regressions stay offline). The editor renders
under a `<Suspense>`, as split-layout mounts the block in the app, so a
resource read that would suspend the whole block shows up here too: read
resources through `createSettledResource`. Test-only `window.pptxFixture`:

- `saved()` / `saves()`: bytes and count of saves;
- `engine()`: the open `PresentationEngine` (outline, render, apply…);
- `errors()` / `notices()`: messages the editor reported;
- `externalEdit(ops, { announce })`: applies `EditOp`s to the stored copy
  with a second engine instance, stores a new version and announces the
  change, as an AI `EditPresentation` call does in the app; `announce: false`
  stores it without telling the editor;
- `storedOutline()`: the stored copy's outline.

Run the browser regressions from `apps/web`; the recipe builds the engine and
the sync Worker first when their sources changed, and the configuration starts
or reuses the fixture. Arguments pass through to Playwright:

```sh
just test-pptx-browser            # or: just test-pptx-browser pptx-ribbon --headed
```

`pptx-a11y.browser.e2e.ts` runs axe-core (injected into the page) over the
editor, each ribbon tab, a selected shape, the panes, a menu, a dialog and
the slide show in both themes; a violation fails it unless `KNOWN` lists it
with its reason. `pptx-keyboard.browser.e2e.ts` covers keyboard focus
(Tab, F6, focus return) and the screen-reader names and announcements.

They cover the slide show staying full screen as it resizes, builds, and
advances (`pptx-present.browser.e2e.ts`), rendering (thumbnails, native charts, real-world decks), typing
with undo and autosave, selecting text by click, double-click, triple-click,
drag, Shift and Ctrl+A (`pptx-text-selection.browser.e2e.ts`), two people
typing in one shared text (`pptx-shared-text.browser.e2e.ts`), dragging and
resizing, panning a zoomed stage with the middle button or Space and a drag
(`pptx-pan.browser.e2e.ts`), the handles' rotate and resize cursors, also on a
rotated shape and while dragged (`pptx-cursors.browser.e2e.ts`), inserting
text boxes, adding
and deleting slides, reloading after an outside edit with and without unsaved
local changes, read-only viewing, and the loading skeleton
(`pptx-loading.browser.e2e.ts`: it holds the slide and the first thumbnail
where the editor draws them, on desktop and phone, until the first slide has
painted). `pptx-ribbon-layout.browser.e2e.ts`
opens every ribbon tab, contextual ones included, at the widths of a 1440px
window at 100%, 140% and 200% zoom and a narrow split, and fails on a caption
spilling out of its button, an icon drawn 0px wide, overlapping controls, or a
control cut off at the row's start; it also checks that groups drop their
captions to icons, rightmost first, when a tab doesn't fit. The ribbon is
PowerPoint's classic one: groups named underneath, large, small, stacked and
split buttons; a tab too wide steps groups down from the right (small
buttons, icons, then one button that opens the group), and Show tabs only
(Ctrl+F1) opens the body over the slide. The same file checks that View ▸
Zoom shows the zoom the slide is drawn at under Fit and steps from it.
`pptx-ribbon-menus.browser.e2e.ts` opens every ribbon dropdown.
`pptx-dialog-close.browser.e2e.ts` closes a dialog in the task that opened
it: a presentation dialog, and the fixture's `openAnimatedDialog`, which
plays the shared desktop open animation the editor's own dialogs skip. Either
must be gone at once, the page taking the next click.
`pptx-shortcuts.browser.e2e.ts` presses PowerPoint's shortcuts twice: on a
desktop, through the app's hotkey root (the fixture mounts it as the app
does), and on a touch tablet, where the root is off and the editor runs the
same table itself. `pptx-keytips.browser.e2e.ts` taps Alt and F10 and types
KeyTips down to a command, a field, and a menu. `pptx-ribbon-sheet.browser.e2e.ts`
taps a split command in the phone sheet (`sheet.html`, the real `RibbonSheet`
and `RibbonSplitButton`): one tile, whose menu leads with the command. The
real-world decks (`corpus/wild/`) are in Git LFS: run `git lfs pull` if they
open as an invalid zip archive. Set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH`
when the bundled browser is not installed. Failure traces and screenshots stay
in the ignored `test-results/` folder.

`/ai-tool-rows.html` mounts the chat rows of `RenderPresentation` and
`EditPresentation` results; its test answers the deck render route with
generated PNGs and checks the rows load slide images only from that route.

## Collaboration

`collaboration.browser.e2e.ts` opens several people (each on its own
`<name>.localhost` origin) on one deck over the real sync service: the
compiled Rust sync Worker in Miniflare (`sync-server.ts`), which
`just ensure-sync-worker` (run by `just test-pptx-browser`) builds into
`services/sync_service/build`.

It covers live edits and selections, concurrent edits to one slide, slides
added at the same time, undo of only your own change, a late joiner, and an
agent's edit to the stored file that no open editor was told about: kept
whether the deck was open (the next save is refused and brings it in) or not
(the next person to open it brings it in). It also covers moving a deck to
shared slide text (format 2) when someone opens it with the upgrade on, the
deck staying in format 1 while someone on a format-1-only version is in it,
a format-1-only version refusing a format-2 deck without writing to it, and
undoing a move after an upgrade while keeping another editor's shared text. With `document`, `user`, `worker`,
`socket`, and `token` query parameters the fixture is one collaborator
(`collab-fixture.tsx`); `window.pptxFixture.collab` exposes the connection
status, the session state, peers, shared entries, and the latest stored
version's outline. `upgrade=1` moves a format-1 deck to format 2 when the
editor finds itself alone in it after opening (the app with the flag on),
`upgrade=force` whoever is present; `reads=1` stands in for a version that
reads format 1 only.
`files` points it at a versioned file store (`startFileStore` in
`sync-server.ts`), which refuses a save based on an older version as the
storage service does; `externalEdit` then stores a version as an agent's edit
does, and `autosave=<ms>` saves to it.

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
