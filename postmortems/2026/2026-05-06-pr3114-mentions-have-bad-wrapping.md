---
pr: 3114
title: "fix(soup): mentions have bad wrapping"
date: 2026-05-06
area: "soup"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/UserMention.tsx"
severity: user-facing
source: enriched
---

# fix(soup): mentions have bad wrapping

[#3114](https://github.com/macro-inc/macro/pull/3114), merged 2026-05-06.

## Symptom

User mentions wrapped poorly in the Markdown editor.

## Root cause

`UserMention.tsx` rendered the mention without `spanMode`.

## Fix

Enable `spanMode` on the mention component. It now uses the inline rendering mode.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
