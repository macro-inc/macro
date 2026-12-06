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

Open `http://127.0.0.1:3018/?deck=generated/kitchen-sink-financial.pptx`. The
header switches between corpus decks or opens a local `.pptx`. Query
parameters: `readonly` for a viewer, `autosave=<ms>` (`0` saves only on
demand), `collab` to open the deck over a local Loro document with the app's
collaborative engine and undo history (no sync service), `theme=<name>`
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

Run the browser regressions (the configuration starts or reuses the fixture):

```sh
bunx playwright test --config src/features/block-pptx/browser-test/playwright.config.ts
```

`pptx-a11y.browser.e2e.ts` runs axe-core (injected into the page) over the
editor, each ribbon tab, a selected shape, the panes, a menu, a dialog and
the slide show in both themes; a violation fails it unless `KNOWN` lists it
with its reason. `pptx-keyboard.browser.e2e.ts` covers keyboard focus
(Tab, F6, focus return) and the screen-reader names and announcements.

They cover the slide show staying full screen as it resizes, builds, and
advances (`pptx-present.browser.e2e.ts`), rendering (thumbnails, native charts, real-world decks), typing
with undo and autosave, selecting text by click, double-click, triple-click,
drag, Shift and Ctrl+A (`pptx-text-selection.browser.e2e.ts`), dragging and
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
`pptx-shortcuts.browser.e2e.ts` presses PowerPoint's shortcuts twice: on a
desktop, through the app's hotkey root (the fixture mounts it as the app
does), and on a touch tablet, where the root is off and the editor runs the
same table itself. Set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH`
when the bundled browser is not installed. Failure traces and screenshots stay
in the ignored `test-results/` folder.

## Collaboration

`collaboration.browser.e2e.ts` opens several people (each on its own
`<name>.localhost` origin) on one deck over the real sync service: the
compiled Rust sync Worker in Miniflare (`sync-server.ts`). Build the Worker
once before running it:

```sh
(\cd services/sync_service && just worker-build)
```

It covers live edits and selections, concurrent edits to one slide, slides
added at the same time, undo of only your own change, a late joiner, and an
agent's edit to the stored file that no open editor was told about: kept
whether the deck was open (the next save is refused and brings it in) or not
(the next person to open it brings it in). With `document`, `user`, `worker`,
`socket`, and `token` query parameters the fixture is one collaborator
(`collab-fixture.tsx`); `window.pptxFixture.collab` exposes the connection
status, peers, shared entries, and the latest stored version's outline.
`files` points it at a versioned file store (`startFileStore` in
`sync-server.ts`), which refuses a save based on an older version as the
storage service does; `externalEdit` then stores a version as an agent's edit
does, and `autosave=<ms>` saves to it.
