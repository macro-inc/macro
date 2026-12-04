---
pr: 12334
title: "fix(agents): give ExecuteCode's acting_as the plain role enum"
date: 2026-11-28
area: "agents"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "ai_toolset"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/inbound/toolset.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/actor.rs"
  - "crates/ai_toolset/src/actor/test.rs"
  - "services/agent_harness_service/src/internal_mcp/test.rs"
  - "services/agent_harness_service/src/internal_mcp/test/acting_as.rs"
severity: user-facing
source: backfilled
---

# fix(agents): give ExecuteCode's acting_as the plain role enum

[#12334](https://github.com/macro-inc/macro/pull/12334), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Since 2026-11-24 00:00Z about a third of Gemini 3.8 Flash agent sessions lose their first `ExecuteCode` call. The model sends the session owner's user id (`macro|<email>`, or the bare email) as `acting_as`, and the internal MCP server refuses it with -32602. Before then this happened in about 1–2% of those sessions.

`acting_as` takes a role, `requester` or `owner`. Two schemas described it:

- Native tools get `add_actor_schema`'s plain `{"type":"string","enum":["requester","owner"]}`.
- `ExecuteCode` derived its schema from `ToolActor`. schemars turns each variant into a `const` subschema that carries its doc comment ("The session owner, subject to approval…"), and the schema transforms rewrite them to `anyOf`. Gemini gets this as written, through `parametersJsonSchema`.

The prompt context names the owner as `<session owner_id="macro|<email>">`. Every refused value was the session owner's id or the owner's bare email, never anyone else's. So the model copies the id of "the session owner" from the prompt into the field.

The 11-24 jump came with v2026.11.23.0, which reached prod between 11-24 00:00Z and 00:05Z. In that release, #11084 removed `BashCodeExecution` and `TextEditorCodeExecution` from the eager tools. Both were native tools that use the owner's access, so each carried the plain-enum `acting_as`. Gemini's eager catalog went from 13 tools to 11. That left `ExecuteCode`'s `const`/`anyOf` form as the only `acting_as` schema Gemini sees eagerly: the eager native tools that remain in code mode take no account. The refusal also quoted the refused value, so the owner's email ended up in the error text.

## Fix

- `ToolActor` now has its own `JsonSchema`: the same inlined plain enum that `add_actor_schema` injects. Native tools get its description, which says the value is a role, never a person's id. `ExecuteCode` replaces that description with its own field doc, which says the same thing.
- `ToolActor` deserializes only `"requester"` or `"owner"`. Any other value fails with "expected requester or owner (a role, never a person id)". The message never repeats the value, and it uses serde's shape, so it survives when the call's content is withheld.
- No id is accepted as an alias: the owner's id, the owner's bare email, someone else's id, a wrong case, empty, null and non-strings are all still refused before code mode runs. Account selection does not change.
- Tests: through the internal MCP endpoint (`tools/list` schema; `tools/call` refusals with and without content withholding; both roles still reach code mode), plus unit tests that the derived schema equals the injected one and that a refusal never repeats the value.
- Regenerated the web tool schemas.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
