---
pr: 1690
title: "fix(mentions): restore chats in mentions search"
date: 2026-02-26
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
severity: user-facing
source: enriched
---

# fix(mentions): restore chats in mentions search

[#1690](https://github.com/macro-inc/macro/pull/1690), merged 2026-02-26.

## Symptom

Chat results were missing from the editor's mentions search.

## Root cause

`MentionsMenuInner` in `MentionsMenu.tsx` omitted `chat` from its search buckets.

## Fix

The menu adds the chat bucket to the search. It also updates the results category label to include agents.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
