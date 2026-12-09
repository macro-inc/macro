---
pr: 8282
title: "fix(channels): keep list previews inert and accessible"
date: 2026-10-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/composed/list-entity/channel.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/preview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/desktop.png"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/proof/mobile.png"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): keep list previews inert and accessible

[#8282](https://github.com/macro-inc/macro/pull/8282), merged 2026-10-19.

## Symptom

Clicking a link or mention in a channel-list or Home preview could activate the embedded item instead of opening the conversation.

## Root cause

Preview callers rendered interactive `StaticMarkdown` inside the clickable row. Marking the entire preview inert would also hide its message text from assistive technology.

## Fix

Add an inert rendering option to `StaticMarkdown.tsx` and use it for wide and narrow channel rows and Home cards. Expose the parsed text once outside the inert subtree so it remains available to screen readers.

## How it was found

_not recorded_

## Prevention

`LexicalMarkdown/component/core/StaticMarkdown.test.tsx` covers accessible text and mention names outside the inert content.

## Prior art

None found.
