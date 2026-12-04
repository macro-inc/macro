---
pr: 3964
title: "fix(snippets): snippets showing in soup when feature flag off"
date: 2026-06-10
area: "snippets"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
severity: user-facing
source: enriched
---

# fix(snippets): snippets showing in soup when feature flag off

[#3964](https://github.com/macro-inc/macro/pull/3964), merged 2026-06-10.

## Symptom

Snippets appeared in the entity list with the snippets feature disabled.

## Root cause

The relevant list presets lacked a snippet exclusion tied to `ENABLE_SNIPPETS`.

## Fix

`soup-filter-presets.ts` derives snippet exclusions from the feature flag. The affected query presets use those exclusions when snippets are disabled.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
