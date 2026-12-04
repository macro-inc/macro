---
pr: 4057
title: "fix(soup): limit 'e' mark done in blocks to inbox/mail referrals"
date: 2026-06-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/use-block-entity-commands.ts"
severity: user-facing
source: backfilled
---

# fix(soup): limit 'e' mark done in blocks to inbox/mail referrals

[#4057](https://github.com/macro-inc/macro/pull/4057), merged 2026-06-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the `'e'` (mark done) hotkey being available from inside any block regardless of origin. #3935 re-added the j/k/e triage flow from within blocks and gated j/k on coming from the inbox or mail views (`canRunListNavigation` in `use-soup-navigation-hotkeys`), but the `'e'` it added to the block hotkey scope had no such check — so e.g. a document opened full screen from the documents view could be marked done with `'e'`.

## How it was found

_not recorded_

## Prevention

`bun type-check` and `biome check` pass.

https://claude.ai/code/session_019ivXTNG6hqX57iJv8BJmSv

## Prior art

_not recorded_
