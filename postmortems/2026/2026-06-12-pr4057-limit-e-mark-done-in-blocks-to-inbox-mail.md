---
pr: 4057
title: "fix(soup): limit 'e' mark done in blocks to inbox/mail referrals"
date: 2026-06-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/use-block-entity-commands.ts"
severity: user-facing
source: enriched
---

# fix(soup): limit 'e' mark done in blocks to inbox/mail referrals

[#4057](https://github.com/macro-inc/macro/pull/4057), merged 2026-06-12.

## Symptom

Pressing E inside a full-screen block opened from a non-triage view could mark its entity done.

## Root cause

The block-scoped E registration in `use-block-entity-commands.ts` lacked the inbox-or-mail origin check used by the J/K triage shortcuts.

## Fix

`canUseMarkDoneHotkey` requires an inbox or mail origin and excludes preview panels. The command menu can still run mark done outside triage without advancing the list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3935](https://github.com/macro-inc/macro/pull/3935): restored in-block triage shortcuts and added the E registration.
