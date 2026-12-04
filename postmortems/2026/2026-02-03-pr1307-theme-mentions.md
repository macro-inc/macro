---
pr: 1307
title: "fix: theme mentions"
date: 2026-02-03
area: "repo"
crates: []
paths:
  - "js/app/packages/block-theme/components/ThemeTools.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx"
severity: user-facing
source: enriched
---

# fix: theme mentions

[#1307](https://github.com/macro-inc/macro/pull/1307), merged 2026-02-03.

## Symptom

Clicking a mention of a system theme could add that theme to the personal theme list.

## Root cause

The existence check in `ThemeMention.tsx` only searched `userThemes()`, excluding themes already available from the system.

## Fix

Check the combined `themes()` list before saving a mentioned theme. In `ThemeTools.tsx`, show the delete action only for a saved theme present in the personal list, and update the mention styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1300](https://github.com/macro-inc/macro/pull/1300): Earlier change to sharing and opening themes.
