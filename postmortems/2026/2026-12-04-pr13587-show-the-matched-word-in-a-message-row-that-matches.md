---
pr: 13587
title: "fix(search): show the matched word in a message row that matches far into its text"
date: 2026-12-04
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/AGENTS.md"
  - "apps/web/src/features/entity/browser-test/search-snippet.browser.e2e.ts"
  - "apps/web/src/features/entity/browser-test/search-snippet.tsx"
  - "apps/web/src/features/entity/composed/list-entity/channel.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-inbox-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-single-line-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/wide-layout.tsx"
  - "apps/web/src/features/entity/extractors-search/search-content.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/search-match-window.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/search-match-window.test.ts"
severity: user-facing
source: written
---

# fix(search): show the matched word in a message row that matches far into its text

[#13587](https://github.com/macro-inc/macro/pull/13587), merged YYYY-MM-DD.

## Symptom

On a phone, a Search row for a message whose match sat far into its text
ended in an ellipsis before the match, so the row gave no hint why it
matched. On dev, one row's match sat 233px into a 33px text box.

## Root cause

Message rows rendered the whole hit with `SearchContent` and let CSS
truncate it from the end. Email and call rows window their text around
the first match with `windowSearchMatch`, but message hits are markdown
(mentions, links, lists), so that string window was never applied to
them. On a phone the channel name also took most of the line, leaving
the text a few dozen pixels.

## Fix

Message rows measure their text box and pass `chars` to `SearchContent`.
`StaticMarkdown` windows the parsed state (`search-match-window.ts`):
lines before the match's line go, then text before the match until it
sits in the row's middle, cut at a word as `windowSearchMatch` cuts. A
mention or other inline node goes whole, so markup never shows raw. The
screen-reader copy still reads the whole message. The channel name is
capped at half the row, as the email sender is.

## How it was found

A user report of phone Search rows, reproduced on dev by measuring the
match's offset against its row's clipping box.

## Prevention

`search-snippet.browser.e2e.ts` renders six far-match rows (phone and
desktop layouts) and fails when a match is not drawn whole, when a
mention shows as markup, or when the screen-reader copy loses the
message's start. `search-match-window.test.ts` covers lists, line
breaks, links, formatting and mentions.

## Prior art

- [#2965](https://github.com/macro-inc/macro/pull/2965) made `windowSearchMatch` reserve the match's width in its budget; the message window follows the same budget.
- [#12131](https://github.com/macro-inc/macro/pull/12131) made `SearchContent` inert with a screen-reader copy; trimming the rendered tree must not trim that copy.
- [#640](https://github.com/macro-inc/macro/pull/640) moved single-line work onto parsed Lexical nodes instead of raw text; the window does the same.
