---
pr: 11002
title: "fix(agent): record Gemini cache reads and output on the chat span"
date: 2026-11-18
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/model/metering_http.rs"
  - "crates/agent/src/model/metering_http/interim_usage.rs"
  - "crates/agent/src/model/metering_http/interim_usage/test.rs"
  - "crates/agent/src/model/metering_http/test.rs"
  - "crates/agent/src/model/metering_http/test/gemini_usage.rs"
severity: user-facing
source: backfilled
---

# fix(agent): record Gemini cache reads and output on the chat span

[#11002](https://github.com/macro-inc/macro/pull/11002), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Datadog showed 0 prompt-cache reads for every Gemini agent call: 0 of 574M input tokens over two days of `chat` spans. A cost analysis concluded from that that Gemini sessions cost 2.9x Claude ones. The cache works. The span was wrong:

- Gemini streams `usageMetadata` on every chunk, and only the final chunk (the one with `finishReason`) has `cachedContentTokenCount` and the final output count.
- Rig's Gemini provider records each chunk's usage onto the same `chat` span. OpenTelemetry keeps every write of an attribute, and Datadog shows the first. So the span always showed the first chunk's counts: `cache_read` 0, and output usually 0 too (median 0 output tokens on Gemini chat spans, 391 on Anthropic).
- Billing reads the final chunk itself (`Facts` in `metering_http`) and was always right.

Measured:
- A local stack running a real Gemini 3.8 Flash session: its `ai_usage` row reads 122,540 of 171,185 input tokens from cache.
- Prod, Nov 12-16: billed `cost_usd` on 1,712 Gemini agent turns came to $103, against $376 if nothing were cached. That is at least 81% of input read from the cache.

## Fix

```
provider bytes ──► Facts / SseDecoder        (billing, unchanged)
              └──► interim_usage filter ──► rig ──► chat span
                   usageMetadata removed from chunks that have
                   candidates but no candidates[0].finishReason
```

Rig then records usage once, from the final chunk, and that first write is the right one.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
