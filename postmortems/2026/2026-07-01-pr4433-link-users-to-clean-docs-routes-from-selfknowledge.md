---
pr: 4433
title: "fix(ai): link users to clean docs routes from SelfKnowledge"
date: 2026-07-01
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/self_knowledge.rs"
severity: user-facing
source: enriched
---

# fix(ai): link users to clean docs routes from SelfKnowledge

[#4433](https://github.com/macro-inc/macro/pull/4433), merged 2026-07-01.

## Symptom

The AI could point users to raw Markdown documentation links or links with tracking parameters.

## Root cause

The citation instructions in `self_knowledge.rs` did not distinguish the model's fetch URL from the user-facing URL.

## Fix

Tell the model to keep using Markdown routes for reading. For citations, it now uses the human-facing page without a Markdown suffix or query string.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
