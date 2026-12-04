---
pr: 10117
title: "fix(ai-toolset): keep tool schemas within Gemini's nesting limit"
date: 2026-11-09
area: "ai-toolset"
crates:
  - "agent"
  - "ai_tools"
  - "ai_toolset"
  - "dynamic_ui"
paths:
  - "crates/agent/src/model/gemini/test.rs"
  - "crates/ai_tools/src/test.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/schema/error.rs"
  - "crates/ai_toolset/src/schema/generate.rs"
  - "crates/ai_toolset/src/schema/generate/test.rs"
  - "crates/ai_toolset/src/schema/mod.rs"
  - "crates/ai_toolset/src/schema/transform/flatten_any_of.rs"
  - "crates/ai_toolset/src/schema/transform/mod.rs"
  - "crates/ai_toolset/src/schema/validate.rs"
  - "crates/ai_toolset/src/schema/validate/depth.rs"
  - "crates/ai_toolset/src/schema/validate/depth/test.rs"
  - "crates/dynamic_ui/AGENTS.md"
  - "docs/guides/add-entity.md"
severity: user-facing
source: backfilled
---

# fix(ai-toolset): keep tool schemas within Gemini's nesting limit

[#10117](https://github.com/macro-inc/macro/pull/10117), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

Since the merge of #9434, which made the `DisplayResults` view schema typed, every Gemini request that carries the chat toolset is rejected with a bare `400 INVALID_ARGUMENT: Request contains an invalid argument.`, which names no field. The fast home-recommendation projection (`home/recommended-fast`, `google/gemini-3.8-flash`) is one such caller. It has produced no successful generation since Nov 4, and each failure returns in about 100 ms, before any tool runs. Before #9540, the same calls failed earlier on the required-field ref loop; once that fix rolled out, this second rejection was all that remained. Bursts of these errors line up with worker restarts, because startup refresh sweeps enqueue regenerations.

Sending the declarations to the Gemini API with a placeholder prompt isolates the cause:

- The 172 chat-toolset declarations together return 400, and `DisplayResults` alone returns 400.
- Gemini rejects a `parametersJsonSchema` deeper than **30** levels, counting every non-empty object or array as a level. `$ref` targets aren't expanded, and the number of tools isn't limited.
- The inlined `DisplayResults` schema is **34** levels deep.

With this change, the full chat, session and code toolsets all return 200.

## Fix

An optional union was generated with a wrapper `anyOf` around the union's own `anyOf`, which spent two levels on nothing:

```
before: { anyOf: [ { anyOf: [A, B], description }, { type: null } ] }
after:  { anyOf: [ A, B, { type: null } ], description }
```

The new `FlattenNestedAnyOf` transform runs after `OneOfToAnyOf` and lifts those branches into the parent. It appends the wrapper's description to the parent's, so no documentation is lost. That brings `DisplayResults` down to exactly 30 levels.

Schema validation now also rejects any tool schema deeper than 30 levels. Toolset construction and the every-tool test therefore fail on the next one instead of production.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
