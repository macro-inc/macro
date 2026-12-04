---
pr: 12719
title: "fix(agent-harness): turn Kimi K3 reasoning off on the Fireworks route"
date: 2026-12-01
area: "agent-harness"
crates:
  - "agent_harness_service"
paths:
  - "docs/design/agent-teammates-captcha.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/fireworks_gateway.rs"
  - "services/agent_harness_service/src/fireworks_gateway/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): turn Kimi K3 reasoning off on the Fireworks route

[#12719](https://github.com/macro-inc/macro/pull/12719), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

On a dev agent teammate, one CAPTCHA run took about 4 minutes. Each of its two Kimi K3 calls through the harness's Fireworks route sat ~55 s waiting on Fireworks (`brain_fireworks.chat` idle time; 409 in / 112 out tokens, then 562 / 64). The solver's model only picks `solve_captcha` and reads its answer.

I replayed the solver's exact first request (captured from a real OpenCode run against a stand-in) directly against Fireworks:

| Request | First byte | Total |
| --- | --- | --- |
| default reasoning, call 1 | 37.7 s | 38.9 s |
| default reasoning, call 2 | 7.1 s | 7.6 s |
| `reasoning_effort: none`, call 1 | 0.8 s | 1.3 s |
| `reasoning_effort: none`, call 2 | 0.6 s | 1.0 s |

OpenCode itself adds little: locally, from the model's tool call to the MCP tool starting took 0.16 s.

## Fix

- `fireworks_gateway::pinned_request` sends `reasoning_effort: "none"` on every call, overriding whatever the caller asked. Pinning it in the harness rather than in the agent's OpenCode config means agents still on the older template get it too.
- `brain_fireworks.chat` records `brain_fireworks.reasoning_effort`.
- Tests assert it on a plain call, a stream that asked for `"high"`, and the null-cap calls.
- The harness `AGENTS.md` and the CAPTCHA design doc say so.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
