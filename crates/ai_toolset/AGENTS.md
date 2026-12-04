# ai_toolset

## What it is

Part of AI: the framework under every AI tool in the product: the `AsyncTool`
trait, JSON schema generation via `schemars`, per-tool context extraction, and
the toolset collection and dispatch `ai_tools` assembles domain tools with.

Read [TOOL_DESIGN.md](TOOL_DESIGN.md) before changing this crate; it is
deliberately stable and widely depended on.

## Start here

- `src/lib.rs` doc comment: a worked multi-context toolset example; read it
  before defining a tool.
- `src/tool.rs`: `AsyncTool`, `ToolAnnotated`, `ToolResult`.
- `src/toolset/traits.rs` + `src/toolset/types.rs`: `AsyncToolCollection` and
  how tools from different contexts combine.
- `src/schema/generate.rs` + `src/schema/frontend_typegen.rs`: the model-facing
  JSON schema and frontend TS types.
- `src/annotations.rs`: required MCP tool annotations.
- `src/actor.rs`: session-only `acting_as` schema injection and trusted
  owner/requester resolution; `src/context.rs`: `RequestContext`,
  `ServiceContext` and `FromRef` extraction.

## Scope

- Owns: the tool trait, schema generation, collection mechanics, and the
  tool-search wire types in `src/tool_search.rs` (`SearchToolsResponse`,
  `LoadToolsResponse`) the agent loop reads loads back from.
- Not here: tool implementations → their domain crates, assembled in `ai_tools`.

## Boundaries

- Depends on: `schemars`, `axum` (for `FromRef` context extraction).
- Used by: nearly every domain crate that defines tools, plus `ai_tools` and
  `agent`.

## Recipes

- Define a tool: implement `AsyncTool` in the owning domain crate → add its
  annotations → wire it into that crate's `inbound::toolset` → `ai_tools` picks
  it up.

## Checks

- `cargo test -p ai_toolset` (`SQLX_OFFLINE` unset).

## Gotchas

- Every tool must declare MCP annotations, or it fails to compile or register.
- `ToolActor` keeps its hand-written `JsonSchema`, the same plain enum
  `add_actor_schema` injects; never derive it. Its refusal names the roles and
  never echoes the value. Public tool inputs stay unchanged.
- Tool input roots stay free of `oneOf`, `anyOf` and `allOf`; put tagged variants
  under a named property. Toolset construction (and its tests) rejects root
  composition.
- A recursive input type must recurse through an optional or nullable field or
  a possibly-empty list: Gemini rejects a `$ref` loop of required fields, so
  generation does too (`src/schema/validate/ref_loop.rs`).
- Gemini rejects schemas nested deeper than `GEMINI_MAX_SCHEMA_DEPTH` (30) with
  a bare 400; generation lifts optional unions out of `anyOf` and rejects what
  is still too deep (`src/schema/validate/depth.rs`).

## Related

- [TOOL_DESIGN.md](TOOL_DESIGN.md) · Skill: `create-ai-tool`
