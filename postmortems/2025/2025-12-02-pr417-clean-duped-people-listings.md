---
pr: 417
title: "fix(mentions): clean duped people listings"
date: 2025-12-02
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu.tsx"
severity: user-facing
source: enriched
---

# fix(mentions): clean duped people listings

[#417](https://github.com/macro-inc/macro/pull/417), merged 2025-12-02.

## Symptom

The mentions picker could show the same person twice when the contact and organization entries shared an email address but had different IDs.

## Root cause

`MentionsMenu` in `MentionsMenu.tsx` merged contact and organization records by `id`. Two records for the same address survived when their IDs differed.

## Fix

`MentionsMenu.tsx` merges organization users and contacts by `email`. Organization users are supplied first so they take precedence for an address already present.

## How it was found

The PR records a contacts response containing two records with the same address and different IDs.

## Prevention

No new regression test added.

## Prior art

None found.
