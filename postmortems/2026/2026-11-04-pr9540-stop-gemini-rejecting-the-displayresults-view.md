---
pr: 9540
title: "fix(dynamic-ui): stop Gemini rejecting the DisplayResults view schema"
date: 2026-11-04
area: "dynamic-ui"
crates:
  - "ai_tools"
  - "ai_toolset"
  - "dynamic_ui"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai_tools/src/test.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/schema/error.rs"
  - "crates/ai_toolset/src/schema/generate.rs"
  - "crates/ai_toolset/src/schema/generate/test.rs"
  - "crates/ai_toolset/src/schema/mod.rs"
  - "crates/ai_toolset/src/schema/validate.rs"
  - "crates/ai_toolset/src/schema/validate/ref_loop.rs"
  - "crates/ai_toolset/src/schema/validate/ref_loop/test.rs"
  - "crates/dynamic_ui/AGENTS.md"
  - "crates/dynamic_ui/src/query.rs"
  - "crates/dynamic_ui/src/snapshots/dynamic_ui__test__the_present_view_schema_is_pinned.snap"
  - "crates/dynamic_ui/src/test.rs"
  - "docs/guides/add-entity.md"
severity: user-facing
source: backfilled
---

# fix(dynamic-ui): stop Gemini rejecting the DisplayResults view schema

[#9540](https://github.com/macro-inc/macro/pull/9540), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Since Nov 3, about half of agent-harness `invoke_agent` model calls and about 15% of `chat_streaming` calls have failed on Gemini with 400 INVALID_ARGUMENT:

> ref loops are only supported if they include optional or nullable property values, or a potentially-zero-length array items, but a ref loop of required fields was found at `$defs.DocumentFilterCombination.anyOf.2.properties.clause.anyOf.0`

Chat (`tools_for(AiHost::Chat)`) sends `DisplayResults` with every request. Its view schema includes the list widget's Soup filter, where `DocumentFilterCombination::Not { clause: Box<DocumentFilterExpression> }` forms a loop of required fields: `not.clause` → expression → combination → `not.clause`. OpenAI and Anthropic accept this schema. Gemini rejects the whole request, so every chat turn sent to a Gemini model failed. Agent sessions present views through ExecuteCode, whose description carries the schema only as text, so session tool schemas weren't affected.

The loop came from #9434 (`840d5dcaea`, "make the typed Rust View the source of truth"), merged 2026-11-03 17:42 UTC (12:42 PM ET). Before it, `DisplayResults`' list `query` was an untyped `{}`. **It shipped Nov 3.** Every agent-harness build after the merge contains it. The agent-harness-service deploys from Deploy on Push at 18:01, 20:16 and 20:48 UTC include it; the last two started at 2:52 and 3:27 PM ET. Those runs use the `dev` GitHub environment; the production promotion isn't visible from the repository.

## Fix

```
before:  not ──required──▶ clause: Expression ──anyOf──▶ Combination ──▶ not ...  (no exit: Gemini 400)
after:   not ──required──▶ clause: Clause                                        (and/or still recurse via arrays)
```

- The model-facing schema now has `not` negate a single clause (`#[schemars(with = "DocumentFilterClause")]`). Nothing is lost: to negate a combination, negate each clause and swap `and`/`or`. Serde and specta are unchanged, so decoding still accepts any expression, stored views still load, and the web's types are identical.
- Schema validation now rejects a `$ref` loop of required fields. Every toolset that would carry one fails to build in tests, as with the existing root-composition rule.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
