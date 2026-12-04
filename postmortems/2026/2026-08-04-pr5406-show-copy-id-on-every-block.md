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
source: enriched
---

# fix(command): show Copy ID on every block

[#5406](https://github.com/macro-inc/macro/pull/5406), merged 2026-08-04.

## Symptom

Copy ID was missing for email, call, or newly created blocks absent from Quick Access.

## Root cause

In `use-block-entity-commands.ts`, the registration required a full entity from the recent-items cache even though copying only needed the block ID.

## Fix

Add `executeById` to the copy action. Register the block command against its existing ID without requiring a cached entity.

## How it was found

The PR body records reproducing the missing command on an email opened directly by URL.

## Prevention

No new regression test added.

## Prior art

None found.
