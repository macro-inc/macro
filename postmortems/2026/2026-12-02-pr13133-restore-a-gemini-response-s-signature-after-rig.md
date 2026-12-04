---
pr: 13133
title: "fix(agent): restore a Gemini response's signature after Rig rolls it back"
date: 2026-12-02
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/model/gemini_replay.rs"
  - "crates/agent/src/model/gemini_replay/test.rs"
  - "crates/agent/src/model/metering_http/test/gemini_usage.rs"
severity: user-facing
source: enriched
---

# fix(agent): restore a Gemini response's signature after Rig rolls it back

[#13133](https://github.com/macro-inc/macro/pull/13133), merged 2026-12-02.

## Symptom

A Gemini turn could stop mid-response with a 400 for an unsigned tool call.

## Root cause

Rig could replay a truncated assistant response after rolling back to a tool call it could not run. The truncated response did not match the digest indexed for the full signed response.

## Fix

`gemini_replay.rs` records response prefixes ending at each tool call for the current turn. It restores the original signed parts when a request matches one of those prefixes.

## How it was found

Production tracing showed Gemini rejecting an unsigned replayed tool call.

## Prevention

`crates/agent/src/model/gemini_replay/test.rs` and `crates/agent/src/model/metering_http/test/gemini_usage.rs` cover rollback and signed replay.

## Prior art

None found.
