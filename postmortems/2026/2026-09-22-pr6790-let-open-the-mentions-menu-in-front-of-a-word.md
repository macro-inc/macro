---
pr: 6790
title: "fix(editor): let @ open the mentions menu in front of a word"
date: 2026-09-22
area: "editor"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts"
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/lexical-core/nodes/InlineSearchNode.ts"
severity: user-facing
source: backfilled
---

# fix(editor): let @ open the mentions menu in front of a word

[#6790](https://github.com/macro-inc/macro/pull/6790), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `mentionsPlugin` no longer passes an after-caret regex to `validTriggerPosition`. The before-caret rule already keeps `@` literal mid-word, and the inline search node only ever holds the characters typed after the `@`, so the word ahead of the caret stays out of the search and the menu opens blank.
- `validTriggerPosition` accepts `after: null` to mean "no constraint on what follows the caret", and its before-caret check now falls back to the previous sibling when the caret sits at offset 0 of a text node. Without that, a word split across text nodes by formatting (`**bo**ld`) would have counted as a word start and triggered mid-word.
- Added `mentionTrigger.test.ts` covering the start-of-word, mid-word, formatting-boundary, trailing-space and empty-paragraph cases, plus the full type-search-insert flow.
- Documented the rule in the documents agent guide.

Only the `@` trigger changed; `:`, `/`, `;` and `#` keep their existing after-caret constraints.

## How it was found

_not recorded_

## Prevention

`bunx vitest run --project core --project lexical-core --project block-md --project channel` — 227 files, 1912 tests pass. `just check` is clean (the two warnings it prints are pre-existing in `mentionsPlugin.ts`).

Exercised in a browser against the local stack, in a markdown document:

[at_mention_in_front_of_word_and_literal_mid_word.mp4](https://cursor.com/agents/bc-8b896558-b01b-41f5-a368-9843c3a5611d/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fat_mention_in_front_of_word_and_literal_mid_word.mp4)

Typing `@` directly in front of `world` opens an unfiltered menu rather than searching for "world":

[Mentions menu open and unfiltered with the caret in front of the word world](https://cursor.com/agents/bc-8b896558-b01b-41f5-a368-9843c3a5611d/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fblank_mention_menu_in_front_of_word.webp)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-8b896558-b01b-41f5-a368-9843c3a5611d?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-8b896558-b01b-41f5-a368-9843c3a5611d&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
