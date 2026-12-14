# system_skills

Macro's built-in agent skills: static text composed with the `prompt` crate, not documents,
so no one can open or edit them; each id is derived from its slug. `src/lib.rs` holds
`SystemSkill` and the `SYSTEM_SKILLS` registry; `src/compose_routines.rs` composes Compose
Routines from `src/compose_routines/*.md`. Docs: `docs/architecture/agent-skills.md`.

## How a skill reaches a session

- Listed and read: `SYSTEM_SKILLS` feeds `ListSkills`/`SearchSkills` (`crates/ai/code_mode/skills`) and
  the web skills menu (`GET /documents/system_skills`); `ReadSkill`, `ReadContent` and
  skill attachments (`crates/documents`) return its `content`.
- Never routed: `auto-skills` routing picks only skill documents.
- Carried by a guide: `agent_code_mode`'s `attached_skill` appends a skill to an SDK
  entity's guide wherever that guide goes, outside the byte budgets. Compose Routines rides
  on the `routines` guide, as `CODE` in code mode and `DIRECT` on hosts that save routines
  with the routine tools.

## Recipes

- Add a skill: a module exporting `SKILL` (slug, name, a prompt section titled with the
  name), registered in `SYSTEM_SKILLS`. To ship it with an SDK area's guide, add the entity
  to `agent_code_mode_core::documentation::attached_skill`.

## Checks

- After changing Compose Routines: `just rust-test -p agent_code_mode_core -p agent_code_mode_inbound -p agent_code_mode_outbound`, and with the pinned
  Deno on `PATH`: `just rust-test -p agent_harness_service --lib -- --include-ignored
  every_catalog_routine_and_example_step_type_checks`.

## Gotchas

- A slug is permanent: renaming it changes the id that attachments and mentions use.
- Compose Routines follows the routines guide (`packages/sdk`), which says what a routine
  is, its events and its cron rule. The skill adds only how a session finds, writes,
  checks, saves and reports a routine, how steps use items (in entity knobs), ping people
  about an item (`macro.notifications.send` from a code step) and tell the owner anything
  else, and `routine_program::CODE_STEPS`. `DIRECT` leaves out `CODE_STEPS`, since
  `CreateRoutine`'s description carries it.
- Keep how steps use items, ping and tell the owner in step with the drafter's
  (`scheduled_action`'s `drafts/finding/items.md` and `finding.rs`) and the SDK's routines
  and notifications guides: all write routines the same owner reviews.
