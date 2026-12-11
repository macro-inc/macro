---
pr: 664
title: "fix(agent-harness): hold the sandboxed coder to Macro staff on every open path"
date: 2026-12-10
area: "agent-harness"
crates:
  - "agent_harness_core"
  - "agent_session_core"
  - "agent_harness_service"
paths:
  - "crates/ai/sessions/agent_harness/AGENTS.md"
  - "crates/ai/sessions/agent_harness/core/src/service/admission.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/quota.rs"
  - "crates/ai/sessions/agent_session/core/src/ports.rs"
  - "postmortems/2026/2026-12-10-pr664-hold-the-sandboxed-coder-to-macro-staff-on-every-open-path.md"
  - "services/agent_harness_service/src/anthropic_gateway.rs"
  - "services/agent_harness_service/src/anthropic_gateway/test.rs"
severity: user-facing
source: written
---

# fix(agent-harness): hold the sandboxed coder to Macro staff on every open path

[#664](https://github.com/macro-inc/macro-internal/pull/664).

## Symptom

A user outside Macro staff could open a sandboxed coder session by naming the
coder bot when creating a managed session. The harness minted an egress
token, wrote the row and asked the sandbox provider for a sandbox.

## Root cause

The staff check lived only in the session worker's command match
(`queue.rs`, `HarnessCommand::Open` and delivery). The managed open path
(`open_managed_session_steps`, used by session creation, routines and warm
rows) never goes through that match, and its only check, `admit_open`, asked
billing for quota. `persona_for_owner` hands every user the managed system
bots, assuming the mention path's rules applied there too.

## Fix

`admit_open`, which every open path calls before egress, row or container,
refuses a sandboxed coder session whose owner is not Macro staff, before
quota. The Anthropic gateway refuses a sandboxed coder session token owned
outside staff, on both endpoints, so a row opened before the check cannot
spend either.

## How it was found

Code reading of the open paths.

## Prevention

`a_managed_sandboxed_coder_open_is_refused_outside_staff_before_anything_exists`
(no row, no egress, no spawn, no billing call) and
`a_sandboxed_coder_session_owned_outside_staff_is_refused` (gateway). Two
quota tests that opened the coder for a non-staff owner now open it for
staff. The harness guide names `admit_open` as the gate a new open path
must call.

## Prior art

- [#7785](https://github.com/macro-inc/macro/pull/7785): dropped the staff gate on egress MCP proxying for in-process
  sessions; the sandboxed coder's gate stayed in the harness, on the mention
  path only.
- [#14316](https://github.com/macro-inc/macro/pull/14316): sandboxes reach Anthropic only through the session gateway, which
  serves any sandboxed coder session; this adds the owner check there.
