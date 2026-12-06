# forms

Role model for `pattern-entity`; keep it exemplary, change the skill when you change the shape.

Forms are questionnaires that are views of a database table: this crate owns
presentation, collaborative authoring, sharing and the response ledger; answers
land as table rows through the `databases` service. All authorization policy
beyond receipt minting lives in `core/src/service.rs`. Loro owns live draft
content; `core/src/drafts.rs` is the validated projection the repo stores. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Recipes

- Add a layout field: `domain/authoring/models.rs` → `edit.rs` → `validate.rs`
  → `outbound/collaborative_layout.rs`.
- Change section rules (gates, `showWhen` branching): `models_forms` →
  `service/layout.rs` (`validate_layout`, `gates_fit_table`) →
  `service/answers.rs` (`evaluate`) → `authoring/validate.rs` →
  `outbound/pg_forms_repo/layout.rs`. A skipped section's answers are ignored
  and count as unanswered.

## Checks

- `cargo test -p forms_core -p forms_inbound -p forms_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- An anonymous form keeps who responded in `form_submission_receipts` (no
  response, row or time) and writes ledger entries with no respondent, a random
  v4 id and the day only. Nothing may join the two: no span, log, event or row
  author names a voter next to a response.
- A form is filed in a folder on its own (`forms.project_id`, owner only); its
  database stays put. The move checks the folder with
  `project_grants::refuse_filing` before swapping inherited grants. Trashing the
  folder returns the form to the root without them
  (`PgFormsRepo::unfile_from_projects`).
- Branding images must be the setter's own uploads
  (`outbound/static_file_images.rs`).
- `set_appearance` needs Edit access, preserves content dates and commits
  history-only activity in the same transaction.
- `POST /forms` attributes creation to the SDK token's `agent_id`, like the
  native tool, so channel delivery shares an agent's poll; access checks still
  run as the plain user.
