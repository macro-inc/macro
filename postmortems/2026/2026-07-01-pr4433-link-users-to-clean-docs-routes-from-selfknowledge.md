---
pr: 4433
title: "fix(ai): link users to clean docs routes from SelfKnowledge"
date: 2026-07-01
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/self_knowledge.rs"
severity: user-facing
source: backfilled
---

# fix(ai): link users to clean docs routes from SelfKnowledge

[#4433](https://github.com/macro-inc/macro/pull/4433), merged 2026-07-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

SelfKnowledge now tells the model to link users to clean docs.macro.com routes (no `.md` suffix, no tracking query params) while still fetching the `.md` variants for reading (macro-2140).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
