---
pr: 8619
title: "fix(channels): keep blank lines in composer drafts"
date: 2026-10-27
area: "channels"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/draft.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/browser-test/draft.html"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "packages/lexical-core/tests/preserve-lines.test.ts"
  - "packages/lexical-core/transformers/index.ts"
  - "packages/lexical-core/transformers/transformers.ts"
severity: user-facing
source: backfilled
---

# fix(channels): keep blank lines in composer drafts

[#8619](https://github.com/macro-inc/macro/pull/8619), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Typing a multi-line draft in a channel, navigating away and coming back
collapses it — every blank line the user typed is gone.

A draft is persisted as internal markdown and re-imported when the composer
mounts again. Internal markdown writes an empty paragraph as a line holding a
single space (`PRESERVE_LINES`). But `$convertFromMarkdownString` normalizes its
input before any transformer runs, and that normalizer calls `trimEnd()` on
every line. The marker became an ordinary blank separator, so `PRESERVE_LINES`
never matched and Lexical removed the paragraph as an empty one.

[Before and after reopening a channel with a drafted blank line](https://cursor.com/agents/bc-771524f2-dfec-441a-9594-4f08d4a49bcb/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdraft-blank-line.png)

## Fix

```
compose     "hello" ¶ "" ¶ "world"
export      hello\n\n \n\nworld          <- empty paragraph as a lone space
import      hello\n\n\n\nworld           <- trimEnd() ate the marker
            hello ¶ world                <- blank separator, paragraph dropped
```

The marker is rewritten to a zero-width space on the way into Lexical, which
`trimEnd()` leaves alone, and `PRESERVE_LINES` matches either form. The sentinel
only exists between `setEditorStateFromMarkdown` and the import, so stored
drafts and messages keep the format they already have, and existing content
written with the old marker renders its blank lines again.

Lines inside fenced code keep their literal space. Fences are found by the
same rules as Lexical's code import, so a shorter fence inside a longer one
stays content. Markdown imported without `PRESERVE_LINES`, such as external
markdown, is left unchanged, since nothing would turn the sentinel back.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/draft.browser.e2e.ts`
- `apps/web/src/features/channel/Input/browser-test/draft.html`
- `apps/web/src/features/channel/Input/browser-test/draft.tsx`
- `apps/web/src/features/channel/Input/browser-test/playwright.config.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/utils.test.ts`
- `packages/lexical-core/tests/preserve-lines.test.ts`

## Prior art

_not recorded_
