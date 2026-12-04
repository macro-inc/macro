---
pr: 3773
title: "fix(ai-tools): clarify activity summary tool routing"
date: 2026-06-04
area: "ai-tools"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/ai_tools/src/search/search_service/content.rs"
  - "rust/cloud-storage/ai_tools/src/search/search_service/name.rs"
  - "rust/cloud-storage/soup/src/inbound/toolset/list_entities.rs"
severity: user-facing
source: enriched
---

# fix(ai-tools): clarify activity summary tool routing

[#3773](https://github.com/macro-inc/macro/pull/3773), merged 2026-06-04.

## Symptom

_not recorded_

## Root cause

The `ContentSearch`, `NameSearch`, and `ListEntities` tool descriptions did not explicitly route activity-summary questions.

## Fix

The search tool descriptions in `content.rs` and `name.rs` direct activity summaries to `ListEntities`. The list tool description says to begin with scoped time, type, channel, or mailbox filters when the request provides them.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3513](https://github.com/macro-inc/macro/pull/3513): Updated AI search tool guidance for email.
