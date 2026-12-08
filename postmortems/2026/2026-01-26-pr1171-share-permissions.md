---
pr: 1171
title: "fix(ai): share permissions"
date: 2026-01-26
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
severity: user-facing
source: enriched
---

# fix(ai): share permissions

[#1171](https://github.com/macro-inc/macro/pull/1171), merged 2026-01-26.

## Symptom

_not recorded_

## Root cause

`$mentionItemFromNode` in `mentionsPlugin.ts` had no explicit chat case when assigning the item and file types used by the sharing flow.

## Fix

Add a `blockName === 'chat'` branch that assigns `chat` to `fileType` and `itemType`. The mention now supplies the chat type to the permissions flow.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
