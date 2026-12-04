---
pr: 1970
title: "fix(search): highlight sender names derived from email local part"
date: 2026-03-16
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: backfilled
---

# fix(search): highlight sender names derived from email local part

[#1970](https://github.com/macro-inc/macro/pull/1970), merged 2026-03-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When searching for a term like "hello" that matches a sender email address (e.g. user@example.com), the search API returns the display name in highlight.sender but not the original query. This meant senders displayed as the email local part (when no full name exists) would not get highlighted. Include the search query terms in senderHighlightTerms when a sender match exists so both named senders and email-derived display names are highlighted.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
