---
pr: 2202
title: "fix: remove console log"
date: 2026-03-26
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
severity: user-facing
source: enriched
---

# fix: remove console log

[#2202](https://github.com/macro-inc/macro/pull/2202), merged 2026-03-26.

## Symptom

Browser console output included focus-change debug logs while using the app.

## Root cause

`js/app/packages/app/component/SoupChatInput.tsx` added three document-level listeners that logged focus events.

## Fix

The module removes its `focusin`, `focusout`, and `focus` debug listeners. Import ordering is also cleaned up.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
