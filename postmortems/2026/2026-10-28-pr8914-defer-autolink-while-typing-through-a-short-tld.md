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
source: backfilled
---

# fix(md): defer autolink while typing through a short TLD

[#8914](https://github.com/macro-inc/macro/pull/8914), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Typing the letter that completes a short curated TLD (for example turning a partial `.c` host into `.co` while more text follows) used to create a mailto autolink in the same Lexical update as the keystroke. That could swallow the typed character and block continuing into a longer TLD such as `.com`.

Task: https://macro.com/app/task/01a17dd8-0962-788e-824d-4e3e2643ab03

## Fix

Live autolink wrapping waits until the caret is no longer inside the match, then wraps and restores the caret in any trailing text. Append-to-existing-autolink only grows the label; a shorter rematch is ignored so a negative shift cannot shrink it via `substring(n<0)`.

```
type the completing letter inside a partial address
        │
        ▼
findNextAutoLinkMatch → mailto candidate
        │
        ▼
caret still in match? ──yes──▶ leave plain text (keep typing)
        │
       no
        ▼
wrap AutoLink + restore caret past the match
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.test.ts`

## Prior art

_not recorded_
