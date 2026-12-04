---
pr: 4330
title: "fix(md): fix media uplaod confirm effect writing to doc history"
date: 2026-06-25
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/media/mediaPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): fix media uplaod confirm effect writing to doc history

[#4330](https://github.com/macro-inc/macro/pull/4330), merged 2026-06-25.

## Symptom

Confirming a Markdown media upload could write the confirmation update back to the document.

## Root cause

In `LexicalMarkdown/plugins/media/mediaPlugin.ts`, `registerMediaPlugin` applied the confirmation update with no history tag.

## Fix

Add the `historic` tag to the existing discrete update. This identifies the confirmation update as historic to document update listeners.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
