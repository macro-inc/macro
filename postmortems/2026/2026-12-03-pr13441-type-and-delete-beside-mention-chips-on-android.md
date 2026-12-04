---
pr: 13441
title: "fix(editor): type and delete beside @mention chips on Android keyboards"
date: 2026-12-03
area: "editor"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/mention-ranking.tsx"
  - "apps/web/src/features/channel/Input/browser-test/people-ranking.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/DecoratorRenderer.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/inlineDecoratorKeyboardPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/pluginManager.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts"
  - "docs/agent-guide/channels.md"
  - "packages/lexical-core/nodes/InlineSearchNode.ts"
severity: user-facing
source: enriched
---

# fix(editor): type and delete beside @mention chips on Android keyboards

[#13441](https://github.com/macro-inc/macro/pull/13441), merged 2026-12-03.

## Symptom

Android keyboards could duplicate text, drop the first letter or lose the caret when typing or deleting next to a mention chip.

## Root cause

The keyboard treated the chip label as text contiguous with the caret, and selecting a mention could leave its search composition active. Native caret and deletion ranges could also point inside the noneditable chip.

## Fix

End mention search composition in `InlineSearchNode.ts`. Add word boundaries around editable inline decorators in `DecoratorRenderer.tsx` and use `inlineDecoratorKeyboardPlugin` to handle native caret placement and deletion inside a decorator.

## How it was found

An Android emulator reproduction used real keyboard taps in the channel composer.

## Prevention

Add a composition case in `LexicalMarkdown/tests/mentionTrigger.test.ts` and replay native input events in `features/channel/Input/browser-test/people-ranking.browser.e2e.ts`.

## Prior art

- [#13334](https://github.com/macro-inc/macro/pull/13334): Fixed opening and using mention search with Android keyboards.
