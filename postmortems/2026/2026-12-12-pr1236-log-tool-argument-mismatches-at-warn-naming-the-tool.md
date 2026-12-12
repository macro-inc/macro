---
pr: 1236
title: "fix(ai-tools): log tool-argument mismatches at warn, naming the tool"
date: 2026-12-12
area: "ai-tools"
crates:
  - "ai_toolset"
paths:
  - "crates/ai/primitives/ai_toolset/src/telemetry/test.rs"
  - "crates/ai/primitives/ai_toolset/src/toolset/tool_object/tool_async.rs"
  - "postmortems/2026/2026-12-12-pr1236-log-tool-argument-mismatches-at-warn-naming-the-tool.md"
severity: internal
source: written
---

# fix(ai-tools): log tool-argument mismatches at warn, naming the tool

[#1236](https://github.com/macro-inc/macro-internal/pull/1236).

## Symptom

About 11.5k ERROR logs a week from `tool_async.rs`, nearly all serde shape
refusals of a model's tool arguments, with no tool name on their span, so they
could not be grouped by tool and drowned real tool faults.

## Root cause

`try_deserialize` shared `log_failure` (always `tracing::error!`) with the
tool-call adapters, so a model's argument mistake, already answered to the
model as `invalid_arguments`, was logged like a service fault. Its
`#[tracing::instrument(skip_all)]` span recorded no fields.

## Fix

The `try_deserialize` span records `gen_ai.tool.name`, and an argument
mismatch logs at WARN (still only its kind inside `withhold_content`). Tool
failures keep logging at ERROR.

## How it was found

Production log volume by source line: 11,526 ERROR events in 7 days at
`tool_async.rs` line 155.

## Prevention

`ai_toolset/src/telemetry/test.rs`
`arguments_that_do_not_fit_log_a_warning_naming_the_tool` captures the events
and asserts WARN, no ERROR, and the tool name on the span.

## Prior art

PR 6363 (`2026-09-11-pr6363-accept-email-targets-and-surface-tool-argument.md`)
put the serde detail into the argument error the model sees; this keeps that
detail but moves the log off ERROR.
