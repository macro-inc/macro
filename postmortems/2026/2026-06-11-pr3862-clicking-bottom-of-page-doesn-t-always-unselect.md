---
pr: 3862
title: "fix: clicking bottom of page doesn't always unselect current selection"
date: 2026-06-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/Block.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/FocusClickTarget.tsx"
severity: user-facing
source: enriched
---

# fix: clicking bottom of page doesn't always unselect current selection

[#3862](https://github.com/macro-inc/macro/pull/3862), merged 2026-06-11.

## Symptom

Clicking below a Markdown document did not always clear the selected text.

## Root cause

In `FocusClickTarget.tsx`, the handler always prevented the default click behavior, suppressing selection clearing.

## Fix

The handler reads the current editor selection first. It allows the default action when a selection is active and suppresses it otherwise.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
