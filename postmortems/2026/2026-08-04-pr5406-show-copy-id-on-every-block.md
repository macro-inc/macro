---
pr: 5406
title: "fix(command): show Copy ID on every block"
date: 2026-08-04
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-copy-entity-id-action.ts"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
severity: user-facing
source: backfilled
---

# fix(command): show Copy ID on every block

[#5406](https://github.com/macro-inc/macro/pull/5406), merged 2026-08-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Copy ID was gated on resolving a full `EntityData` from Quick Access, a recents cache that never indexes emails or calls and misses items created moments ago — so the command silently disappeared, and with no keybinding the command menu is its only entry point. A block is keyed by its entity id, so copy that directly. Verified on an email opened by URL (previously missing, now present and copying the right id) and on a doc (unchanged).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
