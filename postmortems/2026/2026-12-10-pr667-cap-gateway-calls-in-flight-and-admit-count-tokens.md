---
pr: 667
title: "fix(agent-harness-service): cap gateway calls in flight and admit count_tokens"
date: 2026-12-10
area: "agent-harness-service"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/anthropic_gateway.rs"
  - "services/agent_harness_service/src/anthropic_gateway/limits.rs"
  - "services/agent_harness_service/src/anthropic_gateway/limits/test.rs"
  - "services/agent_harness_service/src/anthropic_gateway/test.rs"
severity: user-facing
source: written
---

# fix(agent-harness-service): cap gateway calls in flight and admit count_tokens

[#667](https://github.com/macro-inc/macro-internal/pull/667).

## Symptom

One owner could run any number of Anthropic calls at once through the
harness gateway, overrunning their AI allowance and spending the shared
organisation rate limit. `count_tokens` calls went upstream unadmitted
and unlimited.

## Root cause

`forward` admitted a Messages call against the allowance, but usage was
recorded only when the answer's `UsageMeter` dropped, so concurrent
calls all passed against the same unspent allowance. Nothing else on the
route bounded concurrency. Admission and metering ran only for
`Endpoint::Messages`, so `count_tokens` skipped both.

## Fix

A per-owner `CallLimits` in `anthropic_gateway/limits.rs`:

- Each call holds one of 16 live slots until its answer ends (429 +
  Retry-After beyond that).
- A call whose caller hung up moves to a draining count capped at 32, so
  interrupts don't lock the owner out but abandoned streams stay bounded.
- `count_tokens` is admitted like a message and then paced by a token
  bucket (burst 30, then 1/s).

## How it was found

Code reading of the gateway's admission and metering.

## Prevention

Gateway tests:

- calls beyond the cap are refused and never reach upstream, and a
  finished stream gives its slot back;
- interrupted answers free live slots until the draining cap is full;
- a payer's sessions and teammates share one cap;
- the 31st `count_tokens` call is refused with Retry-After 1;
- calls refused for allowance hold no slot, spend no pace and reach
  nothing.

Unit tests cover slot release and the pace.

## Prior art

None found.
