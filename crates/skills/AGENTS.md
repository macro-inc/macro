# skills

Skill discovery and reading for agents: skills are markdown documents (sub type
`skill`). Three AI tools (`src/inbound/toolset.rs`) and the same use cases over
HTTP for the SDK (`src/inbound/axum_router.rs`, mounted on cognition by
`agent_harness_service`). Editing and storage belong to `documents`; prompt
injection to the agent harness. Design: `docs/architecture/agent-skills.md`.

## Checks

- `cargo test -p skills` (`SQLX_OFFLINE` unset).

## Gotchas

- Code mode hides the three tools in favour of `macro.documents.skills()` and
  `SystemSkill.content()`; change both surfaces together.
- `select_skills` (`src/domain/selection.rs`) is the Jev router that loads the
  skills a request needs (`agent.skill_selection` span).
- Descriptions come from `documents` (`skill_descriptions`); system skills have
  none.
