---
pr: 1217
title: "fix(agent-sessions): keep user ids out of session, egress and memory spans"
date: 2026-12-12
area: "agent-sessions"
crates:
  - "agent_session_core"
  - "agent_session_inbound"
  - "memory_inbound"
  - "agent_egress_outbound"
  - "agent_inmem_inbound"
paths:
  - "crates/ai/primitives/memory/inbound/src/axum_router.rs"
  - "crates/ai/sessions/agent_egress/outbound/src/github_tokens.rs"
  - "crates/ai/sessions/agent_egress/outbound/src/macro_mcp.rs"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine.rs"
  - "crates/ai/sessions/agent_session/core/src/pull_request_links.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/agent_defaults.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/auto_archive.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test/coding_preferences.rs"
  - "postmortems/2026/2026-12-12-pr1217-keep-user-ids-out-of-session-egress-and-memory-spans.md"
severity: user-facing
source: written
---

# fix(agent-sessions): keep user ids out of session, egress and memory spans

[#1217](https://github.com/macro-inc/macro-internal/pull/1217), opened 2026-12-12.

## Symptom

The agent session control, queue, preview, sandbox size, coding preferences,
agent defaults and auto-archive handlers, and the memory handlers, exported a
span whose `actor` attribute was the caller's email address. The pull request
lookup spans recorded the viewer, and the egress token caches and the
in-memory runtime's memory fetch logged the owner, both emails.

## Root cause

A `MacroUserIdStr` and an `ActingEntity` print the email address by `Display`
and `Debug`. The spans named them as fields (`actor = %caller.acting_entity()`,
`%owner`), and `#[tracing::instrument(skip(self))]` recorded the `viewer`
argument.

## Fix

Drop those fields and skip `viewer`. The request span already carries the
opaque `auth.principal_id`.

## How it was found

A security audit of spans against `.agents/rules/observability.md`.

## Prevention

`coding_preferences_spans_carry_no_email` exports the coding preferences
handlers' spans and fails on any attribute holding an `@`. The ast-grep rules
`rust-span-no-user-id` and `rust-instrument-skips-user-id` (#1208) cover the
shapes; these crates can leave their ignores once it merges.

## Prior art

- [#722](https://github.com/macro-inc/macro-internal/pull/722): the same fix in the agent harness and its service.
- [#1208](https://github.com/macro-inc/macro-internal/pull/1208): the same fix in agent tool and skill spans, and the ast-grep rules.
