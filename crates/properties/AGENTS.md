# properties

## What it is

Part of the Databases and CRM features. Entity properties: definitions,
selectable options (including tags), per-entity values, and the CRM
pipeline/stage definitions built on them. Publishes property mutation
events to the `macro.properties` Kafka topic.

## Start here

- `README.md`: the published event catalog (`property.created`,
  `entity_property.updated`, ...) — read before changing anything that writes
  a property or option.
- `src/domain/service_impl.rs` + `src/domain/ports.rs`: the service and the
  writer/notification/permission ports it composes.
- `src/domain/model.rs`: `EntityPropertiesKey`, `PropertyTargetKey`, and the
  CRM team-stage definition constant.
- `src/outbound/properties_pg_repo.rs` +
  `src/outbound/*_queries.rs`: the Postgres adapters, one file per concern
  (definitions, options, entity values, metadata, tag promotion).
- `src/domain/service.rs`: property reads and mutations; Soup does not require a separate definition-reader collaborator.
- `get_property_values`: bounded value-only reads for explicit definition IDs on one authorized entity; empty IDs return no values, not the full property catalog.

## Scope

- Owns: property definitions/options/values and tag promotion across entity
  types.
- Not here: the generic database engine (tables/columns/cells) → `databases`;
  notification delivery → `notification`.

## Boundaries

- Depends on: `entity_access`, `macro_event_broker`, `model_owner`,
  `notification` (optional, `outbound` feature).
- Used by: `databases`, `ai_tools`, `agent_trigger`, `initiative`, `messages`,
  `search_service`, `soup`, `crm`, `graphql_properties`, `properties_service`,
  `services/document_storage_service`, `services/agent_trigger_service`,
  `services/search_processing_service`.
- Keep Soup sort/group SQL in Soup; property-definition authorization must be designed consistently across filters, grouping, and sorting, not added to one path.
- Resolve generic option `status` metadata from stored category/lifecycle through `property_option_queries::attach_status_metadata` in primary-key batches of 100; preserve unresolved IDs and never infer category from a label or builtin identity.
- Preserve raw task Status selections in single/bulk reads; never remove unknown IDs or duplicates before category validation.
- Reject unsupported task Status IDs before persistence; inject the shared rollout and reject disabled Backlog, including same-category transition no-ops, while keeping stored selections readable.
- Box status-enrichment futures at repository call boundaries so nested consumers stay below Rust's future-layout recursion limit.
- `transition_task_status` resolves semantic automation intents in the domain: preserve same-category selections, fall back from hidden review to started, and reject unavailable actions; exact-ID writes remain separate.
- Attach indexed task categories only to valid single Status selections on TASK entities; keep unknown, malformed, and non-task categories absent in single and batch index reads.

## Recipes

- Add a property event: `src/domain/events.rs` → emit it in
  `src/domain/service_impl.rs` after the write succeeds → document it in
  `README.md`'s event table.
- Add a query: `src/outbound/<concern>_queries.rs` → its sibling `_test.rs`.

## Tool contracts

- AI property/tag adapters omit legacy chat targets; this does not change persisted property entity types.

## Checks

- `cargo test -p properties` (`SQLX_OFFLINE` unset; requires local MacroDB).
- `cargo test -p properties --no-default-features --features outbound` to
  check the outbound-only build other services depend on.

- `ExternalChat` currently has no property-storage mapping.

## Gotchas

- Deploy option-value conflict recognition for both the SHA256 and replacement
  string index names before replacing the unique string index; retain both
  names during rollout so duplicate-option writes return typed conflicts.

- `outbound/record_merge` moves a merged CRM record's values and the
  references to it inside the merging domain's transaction, taking each
  row's writer lock in key order first. It never touches database cells,
  which move through the databases write path.
- CRM companies and contacts hold values the same way (`CrmCompany` ↔
  `COMPANY`, `CrmContact` ↔ `CONTACT`): receipts come from `entity_access`'s
  CRM rules (current membership, `crm_access`, hidden records for admins and
  owners only) and skip the owner lookup. Stage, Owner and Revenue are
  company-only (`is_property_applicable_to`); custom definitions are team-wide
  and apply to both.
  `inbound/axum_router/test/crm_contact_access.rs` exercises the HTTP routes
  against real CRM access.

- A user or team definition cannot take a built-in property's name.
  `create_property_definition` answers `PropertiesErr::ReservedName` (HTTP 409,
  the body names the property) from the `SystemPropertyKey` names, comparing
  the whole name without regard to case, as the database's
  `check_property_name_not_system` trigger does. The trigger stays as the
  backstop and raises a bare exception, which would surface as a 500. Database
  columns live in their database's own namespace and are not checked.

- Time logged (`SystemPropertyKey::TimeLogged`, `0x16`) is the sum of a task's
  time entries, written only by `crates/time_tracking`. Every value mutator
  calls `reject_derived_property` first and answers a validation error, for
  internal callers too; a new value mutator calls it as well. Deleting all of
  an entity's properties (`delete_entity_properties`) still removes it.

- A Start Date never lands after the Due Date (`service_impl/start_and_due.rs`).
  Given the writer's zone, which only GraphQL `setEntityProperty.timeZone`
  sends (carried as `SetPropertyValue::Date.time_zone`, `serde(skip)`, so
  REST neither takes nor documents it), a whole day on either side compares
  by the calendar day it names there (`DateValue::day_in`): a start at 15:00
  on a whole day's due date is kept. Two times, and writes without a zone,
  compare by instant.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Docs: `README.md`
