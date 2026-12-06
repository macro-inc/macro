---
pr: 13334
title: "fix(editor): type and delete around @mentions on Android keyboards"
date: 2026-12-03
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/people-ranking.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/actions/actionsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/emojis/emojisPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/skills/skillsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/snippets/snippetsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tags/tagsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/shared/registerInlineMenuTrigger.ts"
severity: user-facing
source: enriched
---

# fix(editor): type and delete around @mentions on Android keyboards

[#13334](https://github.com/macro-inc/macro/pull/13334), merged 2026-12-03.

## Symptom

Android keyboards could leave typed search text beside a selected mention, duplicate or lose text next to chips, or fail to delete a chip.

## Root cause

Mobile `beforeinput` could retain an old target range after opening the inline search. IME composition and caret operations could also extend into an inline decorator's label.

## Fix

`registerInlineMenuTrigger` consumes the original input when it opens a search, and `$removeInlineSearch` ends that composition. `DecoratorRenderer` adds word boundaries around inline chips, and `inlineDecoratorKeyboardPlugin` corrects caret and delete targets inside chips.

## How it was found

Real key taps in an Android emulator reproduced the problems in the channel composer.

## Prevention

`mentionTrigger.test.ts` covers composition cleanup and `apps/web/src/features/channel/Input/browser-test/people-ranking.browser.e2e.ts` replays the keyboard sequences.

## Prior art

- [#6790](https://github.com/macro-inc/macro/pull/6790): Addressed opening mention search next to existing text.
