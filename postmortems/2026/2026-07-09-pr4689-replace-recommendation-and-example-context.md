---
pr: 4689
title: "fix(home): replace recommendation and example context"
date: 2026-07-09
area: "home"
crates: []
paths:
  - "js/app/packages/app/component/home/home-composer-selection.test.ts"
  - "js/app/packages/app/component/home/home-composer-selection.ts"
  - "js/app/packages/app/component/home/home-examples.tsx"
  - "js/app/packages/app/component/home/home-hub.tsx"
  - "js/app/packages/app/component/home/home.tsx"
severity: user-facing
source: enriched
---

# fix(home): replace recommendation and example context

[#4689](https://github.com/macro-inc/macro/pull/4689), merged 2026-07-09.

## Symptom

Repeatedly choosing a Home composer recommendation or example accumulated previous draft text or attachments.

## Root cause

The Home draft handler appended text, and selection handlers changed context without replacing the attachment set.

## Fix

The Home handlers use `home-composer-selection.ts` to replace the entire draft and attachment set. An example without an attachment clears older context.

## How it was found

_not recorded_

## Prevention

`home-composer-selection.test.ts` checks full draft replacement, replacing attachments, and clearing attachments for a selection without context.

## Prior art

None found.
