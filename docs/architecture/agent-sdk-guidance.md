# Agent guidance per SDK area

How an agent learns the rules of an area of Macro (databases, CRM, email,
calendar, channels, tasks, routines, documents, coding agents, search): one
source in the SDK's TSDoc, delivered inline or per turn.

## Source

Each SDK entity's namespace class (and the `search.ts` module comment for
cross-namespace search) carries two agent-only TSDoc block tags:

- `@routing`: one "Use when …; not …" sentence, exactly one per entity. It is
  the entity's description everywhere agents see it, and the question Jev
  answers for it.
- `@agent`: how the area works, when agents need rules beyond the API.

`packages/sdk-docs/src/render.ts` collects both and strips them from the
public reference. `packages/code-mode-sdk/scripts/generate.ts` puts them into
the code-mode catalog (`documentation.json`, built by `crates/ai/code_mode/code_mode_assets`)
as each entity's `description` and `guide`, and appends a namespace's guide to
its `ReadCodeDocs` reference. Generation fails on a missing routing sentence.

## Delivery

```
                         ┌─ owner without `auto-skills` ──────────────────────────┐
code-mode agent turn ────┤  prompt = cross-cutting rules + inline_guides()        │
                         │  turn   = select_documentation(Inline): ≤4 indexes +   │
                         │           expanded symbol references (64 KiB budget)   │
                         └─ owner with `auto-skills` ─────────────────────────────┤
                            prompt = cross-cutting rules (routed_prompt)          │
                            turn   = select_documentation(Selected):              │
                                     Jev over every entity's @routing sentence,   │
                                     parallel calls of 32, 1 s, ≥0.5, top 4 →     │
                                     index + @agent guide + expanded symbol refs  │
direct-tool hosts (chat, channel bot): prompt + inline guides that do not need the SDK
database-only host: base prompt + the databases guide
public MCP: shared rules + databases, CRM and document-content guides;
            DescribeCodeTools returns entities with their guide
```

With agent permissions on for the turn (`CodeModeKind::Permissions`), programs
are written in Macro's SDK language, a TypeScript subset, so the turn reads the
same guidance through `in_language` (`toolset/permissions.rs`): the search
guide's program is swapped for one in the language and `import type` lines of
SDK names are dropped. The language itself is taught by that toolset's
`DescribeCodeTools` topics (`language`, `errors`, `module`, `examples`), its
`ExecuteCode` description and the prompt's `agent_permissions` section. An
`@agent` example that the language refuses (`in`, imports, a data type holding
SDK objects) reaches permissions turns too, so prefer forms valid in both.

The selection runs in the turn's pre-turn join, alongside the memory fetch.
Its span records the Jev calls (`batches`), selected entities, bytes and
status. A call that fails or misses the deadline loses only its own entities;
the turn keeps what the other calls ranked.

The `experiment-subagent-first-delegate-guidance` flag enables guide-first
routing when normal entity routing is off. Local harnesses read it from flagPig. Only the original
`Delegate` action tracked by the receiving replica can use the override. A
complete ranking reserves space for relevant guides and their attached skills
before optional indexes. An incomplete ranking, no relevant areas, guidance
over budget, or missing action provenance after a restart uses ordinary
guidance. The override lasts through the active turn's tool rounds. Later
requests replay ordinary documentation.

## Where to change things

- An area's rules: its namespace's `@agent` block in `packages/sdk/src/entities/`.
- What an entity is for: its `@routing` sentence.
- Which entities direct hosts and MCP carry inline: `GuideHost` and
  `mcp_guides` in `crates/ai/code_mode/agent_code_mode/core/src/documentation.rs`.
- What a permissions turn reads: `crates/ai/code_mode/agent_code_mode/inbound/src/toolset/permissions/`
  (language guides in `guides/`). Flag-off texts stay byte-identical
  (`permissions/test/flag_off.rs` and the hosts' `flag_off` snapshots). Whole
  programs there are fenced `typescript` and must analyze and type-check
  (`every_language_example_type_checks` in `backend_integration_tests`); module
  code is fenced `ts`.
- Measure routing with `entity_route_evaluation` (ignored integration test
  in `crates/testing/backend_integration_tests/tests/agent_code_mode/`; needs `TYPESAFE_API_KEY`).
