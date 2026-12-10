---
pr: 207
title: "fix(ai): turn on the Gemini 4 catalog wherever its key is set"
date: 2026-12-08
area: "ai"
crates:
  - "agent_harness_service"
  - "xtask_local"
  - "docs"
paths:
  - "docs/agent-guide/ai-chat.md"
  - "postmortems/2026/2026-12-08-pr207-turn-on-the-gemini-4-catalog-wherever-its-key-is-set.md"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/config/test.rs"
  - "services/agent_harness_service/src/lib.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
severity: user-facing
source: written
---

# fix(ai): turn on the Gemini 4 catalog wherever its key is set

[#207](https://github.com/macro-inc/macro-internal/pull/207).

## Symptom

Gemini 4 Neon never appeared in the agent model picker; searching "neon" found
nothing, in dev and in production.

## Root cause

The harness built its Gemini 4 client only when both `ENABLE_GEMINI_4_MODELS`
(default `false`) and `GOOGLE_GEMINI_FRONTIER_API_KEY` were set
(`Config::gemini_4_api_key`). The flag was never added to any Doppler config,
so even dev, which had the key, never listed the catalog.

## Fix

The dedicated key is now the only switch: a non-blank key outside local turns
the catalog on. Production still has no key, so it stays off there until the
key is added and the service restarted.

## How it was found

User report with a screenshot of the empty picker search; traced from the
picker to `advertised_models` and the harness config, then read the Doppler
configs.

## Prevention

The config test now asserts the key alone turns the catalog on in dev and
prod and never locally; the agent guide names the key as the switch.

## Prior art

- [#12252](https://github.com/macro-inc/macro/pull/12252) added Neon and
  Carbon behind the opt-in flag that was never set.
- [#14540](https://github.com/macro-inc/macro/pull/14540) fixed the nested pill
  in the same picker's search field.
