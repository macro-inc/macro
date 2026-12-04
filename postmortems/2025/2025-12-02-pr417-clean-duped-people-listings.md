---
pr: 417
title: "fix(mentions): clean duped people listings"
date: 2025-12-02
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(mentions): clean duped people listings

[#417](https://github.com/macro-inc/macro/pull/417), merged 2025-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

the contacts service returns multiples for some entries: for example i get both 
`email=user@example.com id=user@example.com` and `email=user@example.com id=macro|user@example.com`

this pr cleans up the UI for US ONLY - by treating org users as the dedupe base case.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
