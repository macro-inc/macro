---
pr: 7247
title: "fix(command): remove \"Loading results\" text from the command menu"
date: 2026-09-30
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(command): remove "Loading results" text from the command menu

[#7247](https://github.com/macro-inc/macro/pull/7247), merged 2026-09-30.

## Symptom

The command menu displayed Loading results… while entity sources loaded, both above partial results and in an empty category.

## Root cause

`CommandMenuInner` rendered separate loading copy for populated and empty states.

## Fix

Remove the loading banner and placeholder in `CommandMenu.tsx`. Keep the loading check so an empty category shows No results found only after loading settles.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
