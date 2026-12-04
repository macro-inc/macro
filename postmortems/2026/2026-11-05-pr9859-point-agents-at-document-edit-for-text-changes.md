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
source: backfilled
---

# fix(code-mode): point agents at document edit for text changes

[#9859](https://github.com/macro-inc/macro/pull/9859), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Agents on the public MCP report that the SDK can't edit a document's text in place. Two causes:

- The latest production release predates `Document.edit` (#9435), so the deployed SDK and catalog have no such method. Blind test agents on production reported the same limit in 4 of 4 runs and left the documents unchanged. This change does not fix that; the method reaches them with the next release.
- Once it ships, discovery is still uneven. The public `ExecuteCode` text never names the method, the documents guide names only `CreateDocument` and `EditDocument`, which code mode hides, and the `save` methods read like the way to write text. The `tasks` index omits inherited methods, so agents editing a task body looked up `edit` a second time or guessed symbol names.

Blind agents with a replay of the public MCP (generated catalog, real tool text, stubbed execution) found `edit` before and after this change. Task edits dropped from 6, 7 and 4 turns to 4 each, and small edits consistently pass `fast`.

## Fix

- `toolset/shared/program.md`: names `edit(instructions)` for both hosts, moved from the session-only text, and tells small edits to pass `fast`, since a full edit can use most of the execution deadline.
- `Document.edit`: opens with the in-place rule, which is what the entity index shows.
- `save`, `simpleSave`, `prepareSave`: say they are for files and point at `edit`.
- `DocumentNamespace` `@agent`: adds how to change a document's text, for code and direct-tool hosts.
- `Task`: its first sentence, shown in the index, says `Document` methods including `edit` work on it.
- Regenerated web tool types.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/code-mode-sdk/src/documentation.test.ts`

## Prior art

_not recorded_
