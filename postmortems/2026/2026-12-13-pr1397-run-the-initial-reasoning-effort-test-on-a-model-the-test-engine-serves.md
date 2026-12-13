---
pr: 1397
title: "fix(agent-sessions): run the initial reasoning effort test on a model the test engine serves"
date: 2026-12-13
area: "agent-sessions"
crates:
  - "agent_inmem"
paths:
  - "crates/ai/sessions/agent_inmem/outbound/src/manager/test.rs"
severity: ci
source: written
---

# fix(agent-sessions): run the initial reasoning effort test on a model the test engine serves

[#1397](https://github.com/macro-inc/macro-internal/pull/1397).

## Symptom

`Main Tests` (Cloud Storage / test) failed
`initial_reasoning_effort_applies_on_session_new_without_set_config_option`
in `agent_inmem_outbound` on every run since the test landed: "the prompt
\"run with low effort\" never reached the engine".

## Root cause

The test ran its session on Gemini 4 Neon. `run_turn` refuses a Gemini 4
model that the engine's `supported_models()` lacks ("This model is
unavailable."), and the test's `ScriptedEngine` serves `TEST_MODELS`, which
never held Gemini 4 Neon. The prompt was rejected before any turn started.
PR CI skips workspace Rust suites, so the test merged without ever passing.

## Fix

The test uses `anthropic/claude-sonnet-5-5`, which `TEST_MODELS` serves and
which supports `low` effort. The product guard is correct and unchanged.

## How it was found

Failing test on `Main Tests`; reproduced locally and read from the
session's logged ACP frames, where `session/prompt` got the -32602 error.

## Prevention

None beyond the fixed test: `Main Tests` caught it; the gap is that PR CI
does not run workspace Rust suites.

## Prior art

- [#13628](https://github.com/macro-inc/macro/pull/13628): tests merged stale because PR CI skips these suites; same cause class.
- [#12490](https://github.com/macro-inc/macro/pull/12490): introduced the "model is unavailable" wording for refused models.
