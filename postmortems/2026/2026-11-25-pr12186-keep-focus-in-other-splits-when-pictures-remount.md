---
pr: 12186
title: "fix(markdown): keep focus in other splits when pictures remount"
date: 2026-11-25
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - ".agents/rules/web/lexical-nodes.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/BookingLinkMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/TagMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/bridge.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/fixture.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "packages/lexical-core/constants.ts"
severity: user-facing
source: enriched
---

# fix(markdown): keep focus in other splits when pictures remount

[#12186](https://github.com/macro-inc/macro/pull/12186), merged 2026-11-25.

## Symptom

Typing in a chat split could move focus to a neighboring collaborative document and send later keystrokes there.

## Root cause

An automatic media node update could restore Lexical's stored selection into a blurred editor without a DOM-selection suppression tag.

## Fix

Add shared `BACKGROUND_UPDATE_TAGS` for automatic writes. Apply them to media and other decorator updates and avoid writing values that did not change.

## How it was found

The issue surfaced while a collaborator edited the adjacent document.

## Prevention

No new regression test added.

## Prior art

None found.
