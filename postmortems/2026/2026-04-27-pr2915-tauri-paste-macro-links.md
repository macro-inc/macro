---
pr: 2915
title: "fix[tauri]: paste macro links"
date: 2026-04-27
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.ts"
severity: user-facing
source: enriched
---

# fix[tauri]: paste macro links

[#2915](https://github.com/macro-inc/macro/pull/2915), merged 2026-04-27.

## Symptom

Pasting a web app link into the native editor did not recognize it as an internal mention.

## Root cause

`isValidMentionHostname` compared the link hostname with the current origin, which is localhost in Tauri.

## Fix

Add a Tauri-localhost branch in `textPastePlugin.ts`. It accepts recognized production and development app hosts as internal mention targets.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
