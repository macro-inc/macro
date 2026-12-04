---
pr: 10348
title: "fix(markdown): link URLs with underscores sent before they autolink"
date: 2026-11-11
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.test.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/README.md"
  - "packages/lexical-core/tests/auto-link.test.ts"
  - "packages/lexical-core/transformers/auto-link.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): link URLs with underscores sent before they autolink

[#10348](https://github.com/macro-inc/macro/pull/10348), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

A message that is only a URL containing `_`, `*`, `~` or a backtick (common in share links' query strings) renders as plain text instead of a link. Three things line up:

1. The composer links a URL only once the caret leaves it (#8914), so a URL pasted or typed and sent right away is still a plain text node.
2. Lexical's Markdown export escapes `*`, `_`, `` ` `` and `~` in plain text, so the message is stored as `https://example.com/post?a=x\_y`.
3. Import treats any URL containing a Markdown escape as one written to stay literal (#8601), so it renders as plain text.

URLs without those characters are unaffected, because they export unescaped and import links bare URLs.

## Fix

```
before: composer "https://example.com/post?a=x_y"  (plain text, caret at end)
        → stored  https://example.com/post?a=x\_y  → rendered as plain text
after:  composer "https://example.com/post?a=x_y"
        → stored  https://example.com/post?a=x_y   → rendered as a link
        stored    https://example.com/post?a=x\_y  → rendered as a link (older messages)
        stored    https://example\.com/a\_b        → plain text (still deliberately literal)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.test.ts`
- `packages/lexical-core/tests/auto-link.test.ts`

## Prior art

_not recorded_
