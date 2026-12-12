---
pr: 1197
title: "fix(code-mode): accept common argument spellings on the code-mode tools"
date: 2026-12-12
area: "code-mode"
crates:
  - "agent_code_mode_inbound"
  - "agent_harness_service"
  - "agent_inmem_inbound"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai/code_mode/agent_code_mode/inbound/src/toolset.rs"
  - "crates/ai/code_mode/agent_code_mode/inbound/src/toolset/lenient.rs"
  - "crates/ai/code_mode/agent_code_mode/inbound/src/toolset/test.rs"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine/test/flag_off_typescript.json"
  - "services/agent_harness_service/src/internal_mcp/test/flag_off_typescript.json"
  - "services/agent_harness_service/src/public_mcp/tool_service/test/code_mode/flag_off_typescript.json"
severity: user-facing
source: written
---

# fix(code-mode): accept common argument spellings on the code-mode tools

[#1197](https://github.com/macro-inc/macro-internal/pull/1197).

## Symptom

MCP clients' calls to the public code-mode tools were refused before running,
about 1.3k a week: ExecuteCode with `code` or `turn_id`, DescribeCodeTools with
`entities` or `topic`, ReadCodeDocs with `names` or `entities`, or a single
string where a list was expected. The model had to retry with the right shape.

## Root cause

The tool argument structs use `deny_unknown_fields` and accept exactly one
spelling and shape per field. DescribeCodeTools' description said "Request up
to five entity names ... e.g. entities omitted for size", which names
`entities` and never names the field, `names`. The public ExecuteCode takes no
`turn_id`, while models trained on the session tool (or told to send one) add it.

## Fix

Serde aliases (`code` for `source`; `entities` for `names`; `topic` for
`topics`; `names` and `entities` for `symbols`), a dropped `turn_id` on the
public ExecuteCode, and list fields that also accept one value or a
comma-separated string. The advertised schemas keep one spelling; the
DescribeCodeTools description now says `names: [...]`. Other unknown fields
are still refused.

## How it was found

Production "tool call could not be dispatched" logs, grouped by tool and serde
error over seven days.

## Prevention

`agent_code_mode_inbound` `toolset/test.rs`:
`execute_code_accepts_code_for_source_and_ignores_turn_id_on_the_public_tool`,
`describe_code_tools_accepts_common_spellings_of_names_and_topics` and
`read_code_docs_accepts_common_spellings_of_symbols`. A tool description that
shows an argument should show it by its field name.

## Prior art

- [#14284](https://github.com/macro-inc/macro/pull/14284) postmortems/2026/2026-12-06-pr14284-run-macro-s-executecode-when-it-carries-the-turn-id.md: the egress proxy dropped `turn_id` for machine sessions only; outside clients still hit the refusal, fixed here at the tool.
- [#12334](https://github.com/macro-inc/macro/pull/12334) postmortems/2026/2026-11-28-pr12334-give-executecode-s-acting-as-the-plain-role-enum.md: ExecuteCode's argument shape differed from what the model was shown; keep what models are told or tend to send accepted.
