# ai_tool_annotations

## What it is

Pure tool metadata shared by domain tools and the toolset framework.
`ToolAnnotated` requires each tool to declare its title and workspace effect.

## Start here

- `src/lib.rs`: `ToolAnnotated`, `ToolAnnotations`, and `ToolKind`.
- `src/test.rs`: const builders and MCP hint invariants.

## Boundaries

- Has no dependencies, transport types, serialization, or runtime behavior.
- `ai_toolset` re-exports these same declarations at its established paths.
- Keep protocol conversion and tool registration in their owning adapters.

## Checks

- `just rust-test -p ai_tool_annotations`
- `just rust-test -p ai_toolset --test annotation_identity`
