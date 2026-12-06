---
pr: 12975
title: "fix(agent-harness): reach TypeSafe through its typed URL"
date: 2026-12-02
area: "agent-harness"
crates:
  - "agent_harness_service"
  - "ai_tools"
  - "jev"
  - "macro_service_urls"
paths:
  - "crates/ai_tools/src/memory.rs"
  - "crates/jev/src/outbound/system_one.rs"
  - "crates/jev/src/outbound/system_one/test.rs"
  - "crates/macro_service_urls/src/lib.rs"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/agent_harness_service/src/lib.rs"
  - "services/agent_harness_service/src/scheduling.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): reach TypeSafe through its typed URL

[#12975](https://github.com/macro-inc/macro/pull/12975), merged 2026-12-02.

## Symptom

A local harness could not direct Jev-based checks and session decisions to a stand-in service.

## Root cause

Harness client setup used the hard-coded default service host instead of the environment-aware URL type.

## Fix

Build the harness clients through one helper using `TypesafeApiUrl`. Use that type for the memory privacy judge in `ai_tools/src/memory.rs` too.

## How it was found

_not recorded_

## Prevention

Updated client base URL coverage in `jev/src/outbound/system_one/test.rs`.

## Prior art

None found.
