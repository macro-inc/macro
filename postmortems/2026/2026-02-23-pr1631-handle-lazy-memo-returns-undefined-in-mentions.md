---
pr: 1631
title: "fix(mentions-menu): handle lazy memo returns undefined in mentions conroller"
date: 2026-02-23
area: "mentions-menu"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.ts"
severity: user-facing
source: enriched
---

# fix(mentions-menu): handle lazy memo returns undefined in mentions conroller

[#1631](https://github.com/macro-inc/macro/pull/1631), merged 2026-02-23.

## Symptom

The mentions menu could try to use bins before its lazy memo had produced them.

## Root cause

In `MentionsMenuController.ts`, the results path checked `this.buckets()` before iterating but assumed `this.bins()` was defined.

## Fix

The controller reads both values before continuing. It returns an empty result when either buckets or bins are absent.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
