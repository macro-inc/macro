---
pr: 6189
title: "fix(tags): fix link to tag util"
date: 2026-09-04
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/tagNavigation.ts"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(tags): fix link to tag util

[#6189](https://github.com/macro-inc/macro/pull/6189), merged 2026-09-04.

## Symptom

Clicking a rendered tag could open Search without applying that tag's filter.

## Root cause

`tagNavigation.ts` supplied the filter as component parameters, where persisted Search filters could override it during initialization.

## Fix

The tag navigation places `search.filters` in the Search entry state. That state takes precedence over stored Search preferences.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
