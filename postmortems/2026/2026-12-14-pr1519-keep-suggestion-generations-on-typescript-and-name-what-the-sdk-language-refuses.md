---
pr: 1519
title: "fix(agent-permissions): keep suggestion generations on TypeScript and name what the SDK language refuses"
date: 2026-12-14
area: "agent-permissions"
crates:
  - "agent_code_mode"
  - "agent_language"
  - "agent_harness_service"
paths:
  - "crates/ai/code_mode/agent_code_mode/core/src/ports.rs"
  - "crates/ai/code_mode/agent_code_mode/core/src/service.rs"
  - "crates/ai/code_mode/agent_code_mode/core/src/service/test/permissions.rs"
  - "crates/ai/code_mode/agent_language/src/analyze/methods.rs"
  - "crates/ai/code_mode/agent_language/src/parser/expressions.rs"
  - "crates/ai/code_mode/agent_language/src/table.rs"
  - "crates/ai/code_mode/agent_language/tests/messages.rs"
  - "docs/architecture/agent-permissions-gate.md"
  - "postmortems/2026/2026-12-14-pr1519-keep-suggestion-generations-on-typescript-and-name-what-the-sdk-language-refuses.md"
  - "services/agent_harness_service/src/code_mode/permissions.rs"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: written
---

# fix(agent-permissions): keep suggestion generations on TypeScript and name what the SDK language refuses

[#1519](https://github.com/macro-inc/macro-internal/pull/1519).

## Symptom

For owners with `enable-agent-permissions` on, about a third of agent programs were refused by the SDK language analyzer before running. Suggestion generation sessions never got their first program through, ran 36 programs instead of 24 and took about a third longer. In conversations, the analyzer answered common TypeScript with a bare "expected `)`" or an unhelpful index hint, and models retried blindly.

## Root cause

`permissions_apply` exempts a hidden background session only when it has `instructions` (a routine draft). Suggestion generation sessions are hidden and unwatched but are opened with `instructions: None`, so they were gated, and their brief tells the model to run TypeScript helper lines (`import type`, generic arrows, type predicates) that the SDK language refuses. Separately, the parser read `async <T>(…)` as comparisons and `(x): x is T =>` as a parenthesized expression, and K-DATACALL suggested an index for any non-built-in method on data, including SDK methods on a value that had become data.

## Fix

`CodeModeService` asks a new `TypeScriptSessions` port, only after the owner's flag reads on, whether a session keeps TypeScript. The harness answers it from `suggestion_generation_session`. The parser now reports E-TYPEARGS for a generic async arrow and E-ARROWTYPE for a type predicate on an arrow. K-DATACALL names the SDK classes that have the method and says how to get the SDK object back.

## How it was found

Prod span analysis of `agent_permissions.gate` outcomes and `ExecuteCode` results after the internal rollout, compared with flag-off users over the same days.

## Prevention

`agent_code_mode_core` tests cover an exempt session that keeps TypeScript, a flag-on owner's other sessions that stay gated, and a flag-off owner who never asks the port. `agent_language` message tests cover the three new diagnostics.

## Prior art

- #188 introduced the gate and `permissions_apply`; its flag audit says unseen background sessions keep TypeScript.
- #1136 gated subagents, which widened the analyzer's reach in conversations.
