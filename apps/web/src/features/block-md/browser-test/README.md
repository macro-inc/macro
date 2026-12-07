# Document selection toolbar browser fixture

From `apps/web`, run the desktop Playwright suite over the real Markdown
selection popup and the collaborative Lexical editor.

```sh
bunx playwright test --config src/features/block-md/browser-test/playwright.config.ts selection-toolbar.browser.e2e.ts --project chromium
```

Playwright starts and stops Vite and blocks hosted traffic. The fixture seeds a
signed-in test identity, grants edit and comment permissions, and uses the real
document context and Loro undo manager with an in-memory sync source.
`selection-toolbar.html` accepts `?theme=dark`, `?narrow=1` for a 480 px editor,
and a URL-encoded `markdown` parameter to reopen exported content.

Set `MARKDOWN_TOOLBAR_SCREENSHOT_DIR` to capture six screenshots per theme.
Use `MARKDOWN_PREVIEW_TEST_PORT` to select the Vite port and
`PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` to use a system Chromium binary.
