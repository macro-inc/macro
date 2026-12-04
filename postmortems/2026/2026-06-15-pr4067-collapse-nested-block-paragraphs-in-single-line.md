---
pr: 4067
title: "fix(lexical): collapse nested block paragraphs in single-line editors"
date: 2026-06-15
area: "lexical"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/single-line/singleLinePlugin.ts"
severity: user-facing
source: backfilled
---

# fix(lexical): collapse nested block paragraphs in single-line editors

[#4067](https://github.com/macro-inc/macro/pull/4067), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two search-bar fixes: snippet insertion nested block paragraphs inside the single root paragraph (including a trailing-newline empty paragraph that rendered as an extra row), which the single-line plugin's root-child check missed — the plugin now unwraps nested block paragraphs onto the one line. Separately, a long pasted/inserted value grew the search field and pushed the title and nav controls off-screen; contain:inline-size keeps the field's width independent of its text so it truncates within the bar instead.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
