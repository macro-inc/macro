---
pr: 1286
title: "fix(observability): log missing templates, tool access refusals and refused preview SSH at info, not error"
date: 2026-12-12
area: "observability"
crates:
  - "scheduled_action_core"
  - "agent_loop"
  - "channels_inbound"
  - "agent_preview_core"
  - "entity_access_core"
paths:
  - "crates/ai/routines/scheduled_action/core/src/templates.rs"
  - "crates/ai/routines/scheduled_action/core/src/templates/test.rs"
  - "crates/ai/primitives/agent_loop/src/tool_adapter.rs"
  - "crates/ai/primitives/agent_loop/src/tool_adapter/test.rs"
  - "crates/comms/channels/inbound/src/toolset/read_channel_messages.rs"
  - "crates/comms/channels/inbound/src/toolset/read_channel_thread.rs"
  - "crates/comms/channels/inbound/src/toolset/read_channel_message_context.rs"
  - "crates/comms/channels/inbound/src/toolset/test.rs"
  - "crates/ai/sessions/agent_preview/core/src/service.rs"
  - "crates/ai/sessions/agent_preview/core/src/service/test.rs"
  - "crates/entities/access/entity_access/core/src/models.rs"
  - "postmortems/2026/2026-12-12-pr1286-log-missing-templates-tool-access-refusals-and-refused-preview-ssh-at-info.md"
severity: internal
source: written
---

# fix(observability): log missing templates, tool access refusals and refused preview SSH at info, not error

[#1286](https://github.com/macro-inc/macro-internal/pull/1286).

## Symptom

About 450 production ERROR logs a day for normal answers: "scheduled action
not found" from `get_template` (~103), "channel not found" from
`channels.tool.read_messages` (~177), the agent loop's "tool error: User does
not have access to the requested resource" (~117), and "preview access denied"
from `authenticate_ssh` (~55).

## Root cause

`get_template`, `authenticate_ssh` and the channel read tools carried `err` on
`#[tracing::instrument]`, which logs every `Err` at ERROR, and the agent loop
logged every failed tool call at ERROR. A template its author unshared, a model
naming a channel that does not exist or that its user cannot see, and a used or
unknown SSH credential are answers the caller is meant to get, not faults.

## Fix

`get_template` and `authenticate_ssh` drop `err` and log refusals at INFO (a
preview over its limits at WARN); failed reads and an unavailable service stay
at ERROR. `AccessError::is_refusal` names the caller-refusal variants; the
agent loop logs a tool failure caused by one at INFO with its kind only. The
channel read tools drop their own `err`: the agent loop logs the failure and
the `execute_tool` span records it.

## How it was found

Production log volume by message and span.

## Prevention

Level assertions in each crate's tests: a missing template logs INFO and a
failed read ERROR; an access refusal from a tool logs INFO and an internal
access failure ERROR; reading a missing channel logs nothing at ERROR (failed
before the change); a wrong SSH credential logs INFO and an unavailable
service ERROR.

## Prior art

PR 1249 (`2026-12-12-pr1249-log-expected-ping-and-token-revocation-refusals-at-info-not-error.md`),
PR 1276 (refused channel webhook callers) and PR 1236 moved other expected
failures off ERROR. Same lesson: `err` on `instrument` is for faults, so a
function that returns expected refusals logs them itself.
