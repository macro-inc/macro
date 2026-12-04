---
pr: 8914
title: "fix(md): defer autolink while typing through a short TLD"
date: 2026-10-28
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): defer autolink while typing through a short TLD

[#8914](https://github.com/macro-inc/macro/pull/8914), merged 2026-10-28.

## Symptom

Typing through a short top-level domain could swallow a character and prevent finishing a longer email address.

## Root cause

`linksPlugin` wrapped a live autolink while the caret was still within its candidate. A shorter rematch could also shrink an existing label.

## Fix

`linksPlugin.ts` waits for the caret to leave the match before wrapping and preserves the caret in trailing text. The append path only grows existing autolinks.

## How it was found

_not recorded_

## Prevention

`linksPlugin.test.ts` and `links.browser.e2e.ts` cover continuing to type through a short domain.

## Prior art

- [#8601](https://github.com/macro-inc/macro/pull/8601): Expanded bare URL matching in Markdown.
