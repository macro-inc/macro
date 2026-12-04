# crm

## What it is

CRM (Sales): a team's companies, contacts and deal pipelines, the email-driven
population that files them, and the HTTP, AI-tool and GraphQL surfaces over
them. Pipelines are a `databases` consumer.

## Start here

- `src/domain/service.rs`, `src/domain/pipelines.rs`: core use cases.
- `src/domain/auth.rs`: `CrmTeamReceipt`, `CrmCompanyReceipt` and CRM access.
- `src/domain/pipeline_workflows/`, `src/domain/crm_csv.rs`: entry, field and
  CSV operations for agents and the SDK.
- `src/domain/record_import.rs`, `src/domain/import_requests.rs`: idempotent
  creates for HubSpot/Attio imports, keyed by `crm_import_requests` receipts.
- `src/outbound/companies_repo.rs` (+ `*.sql`): companies, contacts, population.
- `SALES_BACKFILL.md`: the legacy-CRM → Sales migration.

## Scope

- Owns: CRM records, pipelines, merges, mailbox removal, email privacy rules.
- Not here: who a user knows → `crates/contacts`; database storage and
  positions → `crates/databases`; web GraphQL mutations → `crates/graphql_crm`.

## Boundaries

- Features: `lookup`, `search` and `email_discovery` are read-only sqlx slices;
  give a new caller the narrowest one.
- Depends on: `entity_access`, `databases`, `filter_ast`, `item_filters`,
  `macro_authorization`, `properties`.
- Used by: `email`, `memory`, `ai_tools`, `soup`, `graphql_crm`, `import`,
  `search_service`, `complete_graph`.

## Checks

- `cargo test -p crm`; for member-access changes also
  `cargo test -p crm --all-features member_access`.
- After query changes: `just prepare_db` from `crates/crm` inside Nix.
- After tool input changes, regenerate tool types per the
  [entity guide](../../docs/guides/add-entity.md#13-ai-and-mcp-tools).

## Gotchas

- Lock order: privacy lock, then domain advisory locks, then entity rows. Never
  wait on a domain or privacy lock after locking entity rows, and never scan
  mailbox history under a domain lock. Population sets a five-second
  `lock_timeout` and returns `CrmError::Contended` so its job retries later.
- Find a contact by address through `crm_contact_emails`; `crm_contacts.email`
  is only the primary. Keep address and per-id reads behind their `OFFSET 0`
  fences; `src/outbound/companies_repo/test/list_companies_for_soup_plan.rs`
  pins the company-list plans on stale statistics.
- `mailbox_removal/qualify.sql` decides what a mailbox alone added. A new table
  naming records adds an `AND NOT EXISTS` probe there (never an `OR`), or
  removal and teardown delete worked-on records.
- Merged records answer to their old ids via `crm_company_aliases` and
  `crm_contact_aliases`: act on the receipt's id, not the requested one. A new
  table naming records also needs a move in `move_owned_rows`.
- `POST /crm/previews` must refuse exactly what the GET record reads refuse;
  `src/outbound/companies_repo/test/previews.rs` compares them, and
  `PipelineRepo::record_names` changes with them.
- A new address, domain or visibility writer adds the transactional hook from
  `src/outbound/companies_repo/email_policy/source_changes.rs`.
- Contribution and privacy controls stay available to members denied CRM
  viewing; record reads recheck `CrmTeamReceipt::check_access`
  (`docs/CRM_EMAIL_PRIVACY.md`).
- Import receipts never expire and are bound to the team the import captured
  (`ImportTeamChanged` otherwise). Import spans record only the error kind.
- Never store an empty `crm_domain_directory` entry: resolved entries are
  permanent, and only the email pubsub workers have a real resolver.
- Don't add `ON DELETE` actions touching the pipeline row: they wait on the
  write guard's lock and hang the request.
- The pipeline `edit` route refuses `sharing` from a scoped agent session
  (`agent_correlation::context::refuse_sharing`); new sharing fields join it.
- The Sales migration is forward-only; revert reading code, never the data.
  `team_crm_settings.default_stages` (`domain/stages.rs`) is template-only for
  new pipelines; `crm_company_deal_copies` records copied Stage/Owner/Revenue
  (`SALES_BACKFILL.md`) so cleanup only removes values matching `source_values`
  / `stage_label`.
- Keep duplicated SQL identical: name sort keys with `SoupItem::name`, the
  search predicate in both company list files, and the company-domain contact
  expression in reads and edits.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md` ·
  Skills: `database-core`, `query-writing`
- Docs: `docs/CRM_EMAIL_PRIVACY.md`, `docs/design/crm-*.md` (contact creation,
  outcome/currency, selective email contribution)
