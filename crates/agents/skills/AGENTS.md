# skills

## What it is

Part of the agent sessions feature. Skill discovery and reading for AI
agents: skills are markdown documents (document sub type `skill`) whose
instructions an agent follows when the skill is referenced in its input.

## Start here

- `src/lib.rs` module doc: the crate's architecture summary (domain/inbound/outbound).
- `core/src/ports.rs` + `core/src/service.rs`: `SkillService` and its
  default implementation.
- `inbound/src/toolset.rs`: the three AI tools — `search_skills.rs`,
  `list_skills.rs`, `read_skill.rs`.
- `inbound/src/axum_router.rs`: the same use cases over HTTP
  for the SDK — `GET /skills[?query=&matchType=]` and `GET /skills/{id}`,
  mounted on cognition by `agent_harness_service`. Code mode hides the three
  tools in favour of `macro.documents.skills()` and `SystemSkill.content()`.
- `core/src/selection.rs`: `select_skills`, the Jev router agents use to
  load the user's skills a request needs (`agent.skill_selection` span).
  Design: `docs/architecture/agent-skills.md`.
- `outbound/src/`: `document_skill_reader.rs` (reads skill content),
  `search_service_searcher.rs` (search), `soup_skill_lister.rs` (listing).

## Scope

- Owns: skill discovery/search/read as AI tools, HTTP routes, and their adapters.
- Not here: the skill document's own editor/storage surface → `documents`;
  how it's injected into a prompt → the agent harness.

## Boundaries

- Depends on: `document_sub_type`, `entity_access` (ports); `outbound` feature
  additionally needs `documents`, `search_service_client`, `soup`,
  `lexical_client`, `item_filters`, `filter_ast`.
- Used by: `agent_tools`, `agent_inmem` (skill routing), `agent_harness_service`
  (cognition `/skills` routes). Descriptions come from
  `documents` (`skill_descriptions`); system skills have none.

## Recipes

- Add a skill tool: `core/src/ports.rs` (port method) →
  `core/src/service.rs` → `inbound/src/toolset/<name>.rs` → register in
  `inbound/src/toolset.rs`.

## Checks

- `cargo test -p skills_core -p skills_inbound -p skills_outbound` (`SQLX_OFFLINE` unset).

## Related

- Skill: `create-ai-tool`, `cloud-storage-hexagonal-architecture`
