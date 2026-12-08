# ai_toolset

The framework under every AI tool: the `AsyncTool` trait, `schemars` JSON
schema generation, per-tool context extraction, and the toolset collection
`ai_tools` assembles domain tools with. It is deliberately stable and widely
depended on: read [TOOL_DESIGN.md](TOOL_DESIGN.md) and the worked example in
the `src/lib.rs` doc comment before changing it or defining a tool (skill
`create-ai-tool`).

## Gotchas

- Every tool must declare MCP annotations (`src/annotations.rs`), or it fails
  to compile or register.
- The tool-search wire types (`src/tool_search.rs`) are also how the agent
  loop finds the tools a history loaded (`tools_loaded_by`). A loaded match
  carries its `parameters`: every provider reads a loaded tool's schema only
  there, so it must stay in the persisted result.
- `ToolActor` keeps its hand-written `JsonSchema`, the same plain enum
  `add_actor_schema` injects; never derive it. Its refusal names the roles and
  never echoes the value. Public tool inputs stay unchanged.
- Tool input roots stay free of `oneOf`, `anyOf` and `allOf`; put tagged
  variants under a named property. Toolset construction (and its tests)
  rejects root composition.
- A recursive input type must recurse through an optional or nullable field or
  a possibly-empty list: Gemini rejects a `$ref` loop of required fields, so
  generation does too (`src/schema/validate/ref_loop.rs`).
- Gemini rejects schemas nested deeper than `GEMINI_MAX_SCHEMA_DEPTH` (30) with
  a bare 400; generation lifts optional unions out of `anyOf` and rejects what
  is still too deep (`src/schema/validate/depth.rs`).
- A result's top-level `transientModelMedia` pixels are for the live call
  only: wherever a result leaves it (history, stream, span content, MCP JSON),
  take them with `take_transient_images` or drop them with
  `strip_transient_images`.
