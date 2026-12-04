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
source: backfilled
---

# fix(agent-harness): reach TypeSafe through its typed URL

[#12975](https://github.com/macro-inc/macro/pull/12975), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

The agent harness built every Jev client at `jev`'s hardcoded TypeSafe host, so a local stack could not point condition checks, decisions, input classification, session retitling or the memory privacy judge at a stand-in. A run on a local stack then either needed a live TypeSafe key or skipped every condition check.

## Fix

- The harness builds its Jev clients through one helper at `macro_service_urls::TypesafeApiUrl`, TypeSafe's host in every environment unless `OVERRIDE_TYPESAFE_API_URL` is set, as `email_focus_worker` already does.
- The memory privacy judge in `ai_tools` uses the same typed URL.
- `SystemOneJev` rejects an API base that is not an absolute http(s) URL with a host when it is built, so a malformed override fails startup instead of the first request, and the harness's error names the override.

No behaviour changes where the override is unset.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
