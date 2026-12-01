# Dynamic UI browser tests

Backend-free Playwright suites for the views agents show in chat. From
`apps/web`:

```sh
bunx playwright test --config src/features/dynamic-ui/browser-test/playwright.config.ts
```

## Generative UI views and screenshots

`views.browser.e2e.ts` renders a views file through the agent transcript's
own path (`ToolCallPart` → `DisplayResultsToolCall`, in the transcript's
message column under the prompt's bubble) at desktop 1280 and phone 390
widths, in light and dark, with `enable-generative-ui` on. It fails if a view
does not render, a chart never finishes loading, or anything scrolls the page
sideways, and saves one screenshot per view per combination.

```sh
GENUI_VIEWS_FILE=/abs/path/views.json \
GENUI_SCREENSHOT_DIR=/abs/path/screenshots \
  bunx playwright test --config src/features/dynamic-ui/browser-test/playwright.config.ts \
  views.browser.e2e.ts --project desktop
```

- `GENUI_VIEWS_FILE`: a JSON array of `{ "id", "prompt", "model", "view" }`,
  where `view` is a decoded view (`{ title?, widgets }`, as
  `crates/dynamic_ui` serializes it). `"status": "running"` shows the call
  still in flight (the loading card). Defaults to
  `../generative-samples.json`, which the widget gallery also shows.
- `GENUI_SCREENSHOT_DIR`: where screenshots go, named
  `<id>--<desktop|phone>--<light|dark>.png`. Defaults to the test's output
  directory.
- `--project desktop`: the suite sets its own viewports, so one project runs
  it. On a machine without Playwright's browsers, set
  `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` to a Chromium. Where host network
  interfaces change (`net::ERR_NETWORK_CHANGED`, a blank page), prefix the
  command with `tests/view-parity/isolated-network.sh ""`.

With no `GENUI_VIEWS_FILE` the suite also checks behaviour on the samples:
a pick in a `choices` widget is sent once as the next message and closes the
question (single and multiple), and with the flag off a new widget shows only
its summary.

The fixture page is `views.html` (`views.tsx`); open it from the suite's dev
server with `?theme=dark` or `?flag=off`.
