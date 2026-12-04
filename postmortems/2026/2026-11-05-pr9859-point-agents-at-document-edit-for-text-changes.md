---
pr: 9859
title: "fix(code-mode): point agents at document edit for text changes"
date: 2026-11-05
area: "code-mode"
crates:
  - "agent_code_mode"
  - "code-mode-sdk"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/inbound/toolset/session/execute_code.md"
  - "crates/agent_code_mode/src/inbound/toolset/shared/program.md"
  - "packages/code-mode-sdk/src/documentation.test.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/documents/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
severity: user-facing
source: enriched
---

# fix(code-mode): point agents at document edit for text changes

[#9859](https://github.com/macro-inc/macro/pull/9859), merged 2026-11-05.

## Symptom

Code-mode agents struggled to find the SDK method for editing text in place, especially on a task.

## Root cause

The public execution prompt omitted `Document.edit`, the docs pointed to tools unavailable in code mode, and the tasks index omitted inherited methods.

## Fix

`toolset/shared/program.md` directs both hosts to `edit(instructions)` and mentions fast mode for small edits. The SDK's document and task documentation surfaces in-place editing and clarifies what save does.

## How it was found

Blind agent runs against a replay of the public tool catalog exposed the extra lookup and editing steps.

## Prevention

`packages/code-mode-sdk/src/documentation.test.ts` updates documentation coverage.

## Prior art

- [#9435](https://github.com/macro-inc/macro/pull/9435): Added the in-place SDK edit method.
