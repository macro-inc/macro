---
pr: 3704
title: "fix(ai): disambiguate inboxes"
date: 2026-06-02
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/prompts/base.md"
severity: internal
source: enriched
---

# fix(ai): disambiguate inboxes

[#3704](https://github.com/macro-inc/macro/pull/3704), merged 2026-06-02.

## Symptom

An agent could interpret a bare “inbox” request as email.

## Root cause

The base tool prompt did not distinguish the unified inbox from an email inbox.

## Fix

`ai_tools/src/prompts/base.md` maps a bare inbox request to the unified inbox via `ListEntities`. It reserves the email interpretation for requests that explicitly mention email.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
