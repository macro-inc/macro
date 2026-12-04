---
pr: 1159
title: "fix(md): make unfurl link data in floating menu reactive"
date: 2026-01-27
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/FloatingLinkMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(md): make unfurl link data in floating menu reactive

[#1159](https://github.com/macro-inc/macro/pull/1159), merged 2026-01-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`unfurlData` wasn't responsive to `linkInfo` so we weren't getting link previews in editor window.

Before:


After:

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
