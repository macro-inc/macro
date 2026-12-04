---
pr: 2393
title: "fix: file type change update quick access provider name"
date: 2026-04-06
area: "repo"
crates: []
paths:
  - "js/app/packages/core/context/quickAccess/QuickAccessProvider.tsx"
severity: user-facing
source: enriched
---

# fix: file type change update quick access provider name

[#2393](https://github.com/macro-inc/macro/pull/2393), merged 2026-04-06.

## Symptom

Changing a file type could leave a duplicate extension in Quick Access.

## Root cause

`historyItemToEntity` formatted `item.name`, which could already include an extension.

## Fix

`QuickAccessProvider.tsx` prefers `rawName` for formatting and falls back to `name` if the raw value is absent.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
