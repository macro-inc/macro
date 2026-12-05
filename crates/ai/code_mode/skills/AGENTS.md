# skills

Skill discovery and reading for agents: skills are markdown documents (sub type
`skill`). Three AI tools (`inbound/src/toolset.rs`) and the same use cases over
HTTP for the SDK (`inbound/src/axum_router.rs`, mounted on cognition by
`agent_harness_service`). Editing and storage belong to `documents`; prompt
injection to the agent harness. Design: `docs/architecture/agent-skills.md`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p skills_core -p skills_inbound -p skills_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Code mode hides the three tools in favour of `macro.documents.skills()` and
  `SystemSkill.content()`; change both surfaces together.
- `select_skills` (`core/src/selection.rs`) is the Jev router that loads the
  skills a request needs (`agent.skill_selection` span).
- Descriptions come from `documents` (`skill_descriptions`); system skills have
  none.
