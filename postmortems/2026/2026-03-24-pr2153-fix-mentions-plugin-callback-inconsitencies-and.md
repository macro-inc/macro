---
pr: 2153
title: "fix(core-md): fix mentions plugin callback inconsitencies and add tests"
date: 2026-03-24
area: "core-md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/builder/BuilderTestPage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "js/app/packages/core/component/LexicalMarkdown/tests/mentionCallbacks.test.ts"
severity: user-facing
source: enriched
---

# fix(core-md): fix mentions plugin callback inconsitencies and add tests

[#2153](https://github.com/macro-inc/macro/pull/2153), merged 2026-03-24.

## Symptom

Mention lifecycle callbacks could miss a mention as it was removed.

## Root cause

The mutation listener in `mentionsPlugin.ts` looked up destroyed nodes in the current editor state, after those nodes were gone.

## Fix

The listener reads `prevEditorState` for destroyed mentions and the current state for other mutations. The builder test page also wires up an on-create callback.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/component/LexicalMarkdown/tests/mentionCallbacks.test.ts` checks creation for each supported mention type and removal when the editor is cleared.

## Prior art

None found.
