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
source: enriched
---

# fix(agent): record Gemini cache reads and output on the chat span

[#11002](https://github.com/macro-inc/macro/pull/11002), merged 2026-11-18.

## Symptom

Gemini chat spans showed zero cache reads and often zero output tokens even when usage was recorded.

## Root cause

Rig recorded interim chunk usage to the same span before the final counts arrived, and Datadog displayed the first attribute value.

## Fix

Filter interim Gemini usage from the stream forwarded by `MeteredHttpClient`. Keep final usage available for the span and existing billing metering.

## How it was found

The team compared span counts with recorded usage from a local session and billed production turns.

## Prevention

Cover chunk filtering in `crates/agent/src/model/metering_http/interim_usage/test.rs` and end usage in `test/gemini_usage.rs`.

## Prior art

None found.
