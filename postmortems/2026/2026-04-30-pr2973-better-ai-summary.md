---
pr: 2973
title: "fix(call): better ai summary"
date: 2026-04-30
area: "call"
crates: []
paths:
  - "rust/cloud-storage/call/src/domain/ports.rs"
  - "rust/cloud-storage/call/src/domain/service.rs"
  - "rust/cloud-storage/call/src/outbound/ai_call_summarizer.rs"
  - "rust/cloud-storage/call/src/outbound/ai_call_summarizer/test.rs"
severity: user-facing
source: enriched
---

# fix(call): better ai summary

[#2973](https://github.com/macro-inc/macro/pull/2973), merged 2026-04-30.

## Symptom

Calls with no substantive transcript could get a saved placeholder summary.

## Root cause

The `CallSummarizer` interface in `rust/cloud-storage/call/src/domain/ports.rs` required a summary string even for silence or fragmented speech.

## Fix

Return an optional summary, have `ai_call_summarizer.rs` parse the null sentinel, and skip persistence in `service.rs` when the result is absent. The caller can now leave the summary empty for an uninformative transcript.

## How it was found

_not recorded_

## Prevention

Test the sentinel, empty input, and preservation of real summary text in `rust/cloud-storage/call/src/outbound/ai_call_summarizer/test.rs`.

## Prior art

None found.
