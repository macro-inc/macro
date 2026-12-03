# system_skills

## What it is

Agent skills: Macro's built-in skills, available to every user. Each is
static text composed with the `prompt` crate, not a document, so no one can
open or edit it; its id is derived from its slug.

## Start here

- `src/lib.rs`: `SystemSkill`, the `SYSTEM_SKILLS` registry, lookup by id.
- `src/compose_routines.rs`: Compose Routines, writing a routine from a
  chat, and the example of a skill that comes with an SDK area's guide.
  Its text is in `src/compose_routines/*.md`; the module composes it.

## How a skill reaches a session

- Listed and read: `SYSTEM_SKILLS` puts each skill's id and name in
  `ListSkills`/`SearchSkills` (`crates/agents/skills`) and the web app's skills menu
  (`GET /documents/system_skills`); `ReadSkill`, `ReadContent` and skill
  attachments (`crates/documents/documents`) return its `content` (`PROMPT` for
  Compose Routines).
- Never routed: `auto-skills` routing picks only skill documents.
- Carried by a guide: `agent_code_mode`'s `attached_skill` appends a skill to
  an SDK entity's guide wherever that guide goes, outside the byte budgets.
  Compose Routines rides on the `routines` guide, as `CODE` in code mode and
  `DIRECT` on hosts that save routines with the routine tools.

## Recipes

- Add a skill: a module exporting `SKILL` (slug, name, a prompt section
  titled with the name) → register it in `SYSTEM_SKILLS`.
- Have it come with an SDK area's guide: add the entity to
  `agent_code_mode_core::documentation::attached_skill`.

## Checks

- `cargo test -p system_skills`
- If you change Compose Routines: `cargo test -p agent_code_mode_core -p agent_code_mode_inbound -p agent_code_mode_outbound`, and its
  example step's type check, with the pinned Deno on `PATH`:
  `cargo test -p agent_harness_service --lib -- --include-ignored
  every_catalog_routine_and_example_step_type_checks`.

## Gotchas

- A slug is permanent: renaming it changes the skill's id, which
  attachments and mentions refer to.
- Compose Routines comes after the routines guide (`packages/sdk`), which
  says what a routine is, its events and its cron rule; the skill adds only
  how a session finds, writes, checks, saves and reports a routine, how steps
  use items (in entity knobs), ping people about an item
  (`macro.notifications.send` from a code step) and tell the owner anything
  else, and `routine_program::CODE_STEPS`. `DIRECT`
  leaves out `CODE_STEPS`, since `CreateRoutine`'s description carries it.
- Keep how steps use items, ping and tell the owner in step with the
  drafter's (`scheduled_action`'s `drafts/finding/items.md` and
  `finding.rs`) and with the SDK's routines and notifications guides: all
  write routines the same owner reviews.

## Related

- Docs: `docs/architecture/agent-skills.md`
