---
pr: 852
title: "fix(soup/md): add override for quote nodes in list"
date: 2026-01-08
area: "soup/md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/theme.ts"
severity: user-facing
source: enriched
---

# fix(soup/md): add override for quote nodes in list

[#852](https://github.com/macro-inc/macro/pull/852), merged 2026-01-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`LexicalMarkdown/theme.ts` adds a `quote` style override to the list preview theme. It sets a left border, left padding, italic text, and reduced text color opacity.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
