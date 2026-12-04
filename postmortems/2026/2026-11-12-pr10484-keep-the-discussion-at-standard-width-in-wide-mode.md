---
pr: 10484
title: "fix(markdown): keep the discussion at standard width in wide mode"
date: 2026-11-12
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/browser-test/playwright.config.ts"
  - "apps/web/src/features/block-md/browser-test/wide-mode.browser.e2e.ts"
  - "apps/web/src/features/block-md/browser-test/wide-mode.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(markdown): keep the discussion at standard width in wide mode

[#10484](https://github.com/macro-inc/macro/pull/10484), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Wide mode for Markdown documents (#10402) widens the document's content
column, and the Discussion under the document is rendered inside that
column, so it went wide too. With wide mode on, the Discussion header
moved to the pane's left edge, the thread centered in the wide column, and
the composer started at the left at a different width. Wide mode should
widen only the document body; the Discussion should look the same with it
on or off.

## Fix

- `Notebook.tsx`: wrap `DocumentDiscussion` in the standard 768px column,
  centered (`mx-auto max-w-3xl`). Outside wide mode the content column is
  already that width or narrower, so the wrapper changes nothing there or
  on phones.
- Wide mode browser suite: the fixture can now sign a synthetic viewer in
  (`?discussion`), and new tests answer the document's message requests
  with one thread and a reply (every other request outside the test's dev
  server gets a 404), then check at 1000px, 1600px and on a 1194px touch
  tablet that the Discussion header, comment, reply and composer stay put
  when wide mode is turned on and off. They fail without the
  `Notebook.tsx` change.
- The suite's `webServer.cwd` resolved to `apps/` (copied from a config one
  directory deeper), so Vite started without the web app's config and the
  suite never reached a page. It now starts in `apps/web`.
- `docs/agent-guide/documents.md`: the wide mode section says the
  Discussion keeps the standard column.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/browser-test/playwright.config.ts`
- `apps/web/src/features/block-md/browser-test/wide-mode.browser.e2e.ts`
- `apps/web/src/features/block-md/browser-test/wide-mode.tsx`

## Prior art

_not recorded_
