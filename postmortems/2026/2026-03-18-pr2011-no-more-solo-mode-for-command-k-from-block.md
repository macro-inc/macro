---
pr: 2011
title: "fix(command): no more solo-mode for command k from block"
date: 2026-03-18
area: "command"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/use-block-entity-commands.ts"
severity: user-facing
source: enriched
---

# fix(command): no more solo-mode for command k from block

[#2011](https://github.com/macro-inc/macro/pull/2011), merged 2026-03-18.

## Symptom

Pressing Command-K in a block could open a command menu restricted to that entity.

## Root cause

The block-scoped handler in `use-block-entity-commands.ts` opened `CommandState.openForEntityAction` when it found a current entity.

## Fix

Remove the block-specific Command-K registration and its disposal logic. The block no longer intercepts that shortcut to open entity-only mode.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
