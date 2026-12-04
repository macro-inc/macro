---
pr: 5684
title: "fix(tags): block tag menu click outside from tiggering list select"
date: 2026-08-17
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/EntityRowTags.tsx"
  - "apps/web/src/features/property/tags/TagPicker.tsx"
severity: user-facing
source: enriched
---

# fix(tags): block tag menu click outside from tiggering list select

[#5684](https://github.com/macro-inc/macro/pull/5684), merged 2026-08-17.

## Symptom

Clicking outside the tag picker in a Soup row could activate the list item beneath it.

## Root cause

The tag picker did not block the outside click that dismissed it.

## Fix

`EntityRowTags.tsx` enables `withClickBlock` for tag chips and overflow menus. `TagPicker.tsx` uses that option to consume the dismissal click.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
