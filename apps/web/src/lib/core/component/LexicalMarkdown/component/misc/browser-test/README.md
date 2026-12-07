# Block browser regressions

Heading folds, callouts, and toggle blocks, each in its own fixture.

From `apps/web`, run:

```sh
bunx playwright test --config src/lib/core/component/LexicalMarkdown/component/misc/browser-test/playwright.config.ts
```

Set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` to use an installed Chrome, and
`HEADING_FOLDS_TEST_PORT` to move the harness's Vite server off port 3006.
On a machine out of inotify instances (Vite fails with `EMFILE`), add
`CHOKIDAR_USEPOLLING=1`.

The fixture mounts a Lexical editor in the document editor's layout (a
positioned container around a full-width root, in a 24px gutter) with the real
heading-folds plugin and `HeadingFoldControls`. On desktop, tablet touch, and
phone touch it checks that the chevron sits in the gutter and on screen (a
36px touch target reaching at most 6px over the text), shows on hover or always
on touch, folds nested sections, restores folds after a reload, and that
Mod+Enter and Enter after a folded heading behave. No network is used.

The callouts fixture (`?theme=dark` for dark) imports GitHub alerts into
callouts and checks the tone menu on the icon (Markdown and undo follow it),
Enter twice leaving a callout, Backspace at its start unwrapping it, turning a
block into a callout and back, and a read-only icon without a menu. Set
`CALLOUT_SCREENSHOTS=<dir>` to save light, dark and menu screenshots. Phones
are skipped.

The toggle fixture imports collapsible Markdown and exercises the chevron,
Mod+Enter, Enter in open and closed titles, Backspace, `>> ` and quote
shortcuts, selection conversion, and undo. It checks a paragraph, list, and
image collapse together, the read-only caret stays inert, and print reveals
hidden content. It also covers deletion at a closed boundary, keyboard
activation of the chevron, caret restoration after a simulated remote close,
table-cell restrictions, and temporary find disclosure in a read-only editor.
Set `TOGGLE_SCREENSHOTS=<dir>` to save light and dark editor screenshots.
