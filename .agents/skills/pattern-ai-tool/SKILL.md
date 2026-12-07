---
name: pattern-ai-tool
description: "How AI tools are built here end to end — an AsyncTool in the owning domain crate's inbound toolset, its context, assembly in ai_tools, schema generation, and the web renderer. Load before adding, changing, or removing an AI tool or toolset, or when a tool's schema is rejected by a model provider."
---

# AI tool pattern

A tool is an inbound adapter: it parses model input, calls the owning domain
service, and returns a result the model and the UI can read. The framework is
`crates/ai/primitives/ai_toolset` (don't change it without reading its `TOOL_DESIGN.md`);
`crates/ai/primitives/agent_tools` assembles every domain's tools for chat, agent sessions, and
MCP. Read `crates/ai/primitives/ai_toolset/TOOL_DESIGN.md` (design: workflows not endpoints,
few parameters, enums) and the example in `crates/ai/primitives/ai_toolset/src/lib.rs` first.

## Role model

`crates/documents/documents/inbound/src/toolset/rename_document.rs`: a small
`AsyncTool` in the owning crate's inbound toolset that parses few parameters,
authorizes by receipt, calls one domain method, and returns a typed result.

Don't copy: tools that live in `crates/ai/primitives/agent_tools` instead of their domain crate,
or tools that take map-typed parameters.

## Steps

1. **Write the tool** in the owning crate:
   `crates/<group>/<crate>/inbound/src/toolset.rs` declares the toolset and its context;
   each tool is `inbound/src/toolset/<tool>.rs`. A tool is a struct deriving
   `Deserialize` and `JsonSchema` with `#[schemars(title, description)]` on the
   struct and `#[schemars(description)]` on every field, implementing
   `AsyncTool<Context>` and declaring its MCP annotations
   (`crates/types/models/ai_tool_annotations/src/lib.rs`). Copy
   `crates/documents/documents/inbound/src/toolset/rename_document.rs`; more in
   `crates/email/email/inbound/src/toolset/` and `crates/search/soup/soup/inbound/src/toolset/`.
2. **Context.** Reuse an existing context if it already has what you need;
   otherwise define one in `toolset.rs` (`DocumentToolContext`), `Clone` and
   derivable from `ToolServiceContext` through `FromRef`.
3. **Assemble** in `crates/ai/primitives/agent_tools/src/lib.rs`
   (`.add_subtoolset::<YourToolContext>(your_toolset())`); add the context field
   to `ToolServiceContext` in `crates/ai/primitives/agent_tools/src/tool_context.rs` and build it
   in `crates/ai/primitives/agent_tools/src/build_context.rs`. A tool added to an existing domain
   toolset needs no change here.
4. **Infra**, only for new env vars or AWS resources:
   `infra/packages/shared/src/ai_tools.ts` (`getAiToolsInfra()`), plus Doppler
   and service URLs per [pattern-config](../pattern-config/SKILL.md).
5. **Schemas.** From `apps/web`: `bun gen-tools` (runs
   `crates/ai/primitives/agent_tools/src/bin/gen_tool_schemas.rs` and writes TypeScript to
   `apps/web/src/lib/service-clients/service-cognition/generated/tools/`).
6. **Renderer.** `bun check` in `apps/web` reports the missing entry in
   `toolHandlers` (`apps/web/src/lib/core/component/AI/component/tool/handler.tsx`).
   Add `YourTool.tsx` beside it with `createToolRenderer`, wrapped in `BaseTool`,
   and always surface the result in its expandable `response` (copy `Search.tsx`
   or `ListEntities.tsx`; `ReadContent.tsx` for text results).

## Rules

- The tool calls the domain service with an access receipt or the acting
  principal; no authorization branches or SQL in the tool
  ([pattern-permissions](../pattern-permissions/SKILL.md), CS-53).
- AI-tool schemas are `schemars::JsonSchema`; HTTP schemas are utoipa (CS-59).
- Tracing: `ai_toolset::ToolSet::try_tool_call` already opens `execute_tool`
  spans; don't open tool spans or record arguments/results (CS-55).
- Metering on every invocation path, including MCP (CS-21).
- Tool responses stay valid members of the message chain (CS-38).

## Gotchas

- Provider schema limits are checked when toolsets are built: no
  `oneOf`/`anyOf`/`allOf` at the input root (put variants under a named
  property), no `$ref` loop through required fields, at most 30 levels deep
  (Gemini). Map types (`HashMap`) are rejected (strict tool use needs
  `additionalProperties: false`); use a `Vec` of key/value structs.
- Removed tools keep a schema in `crates/ai/primitives/agent_tools` so old chats still render;
  historical parsing stays in `frontend_compat.rs`.
- Code mode and MCP expose tools differently from chat (`tools_for`,
  `tools_for_agent_code_mode` in `crates/ai/primitives/agent_tools/src/lib.rs`); check which hosts
  should see the tool.

## Test

`cargo test -p <domain crate>` for the tool against fakes of its domain
service; `cargo test -p agent_tools` (host registration tests catch a tool missing
from a host). Then `bun check` and `bun format` in `apps/web`. Try it in a local
chat or agent session and find its `execute_tool` span
([`live-debug`](../live-debug/SKILL.md)).
