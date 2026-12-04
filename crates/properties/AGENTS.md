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
- `src/domain/model.rs`: `EntityPropertiesKey` and `PropertyTargetKey`.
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
- Select generic option `status_category` in the existing option read and convert it through the database model; never add per-option or enrichment round trips.
- Preserve raw selections for every `is_status` definition in single/bulk reads; never remove unknown IDs or duplicates before category validation.
- Reject new task Status assignments outside this build's supported builtin IDs before option validation or persistence; keep unknown stored selections readable.
- `transition_task_status` preserves same-category selections and selects a supported default for the requested category; catalog visibility and retirement policy belong to custom-status support.
- Index categories for valid single selected status options on any entity type and definition; malformed selections and foreign-definition IDs stay unresolved.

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

- `outbound/record_merge` moves a merged CRM record's values and the
  references to it inside the merging domain's transaction, taking each
  row's writer lock in key order first. It never touches database cells,
  which move through the databases write path.
- CRM companies and contacts hold values the same way (`CrmCompany` ↔
  `COMPANY`, `CrmContact` ↔ `CONTACT`): receipts come from `entity_access`'s
  CRM rules (current membership, `crm_access`, hidden records for admins and
  owners only) and skip the owner lookup. Custom definitions are team-wide
  and apply to both. Deals live on pipeline entries: Stage, Owner and Revenue
  (`SystemPropertyKey::COMPANY_DEAL_FIELD_UUIDS`) and a team's "Deal Stage"
  definition (`is_company_deal_definition`; the team's is single-select text,
  as the copy reads it, and a team's own "Deal Stage" of another type is an
  ordinary property) apply to nothing, every value
  mutator refuses them (`reject_company_deal_field`, for internal callers
  too), and every read and listing leaves them out, so the values companies
  hold stay as copied until the cleanup release deletes them. Removing an
  option of or deleting a "Deal Stage" value on anything but a company (a
  contact that was given one) stays allowed: the cleanup compares only
  company values.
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

- `domain::ports::WholeDayDates` is the per-user `enable-whole-day-dates`
  rollout (`outbound::whole_day_dates`: on for everyone on a local stack, the
  user's PostHog flag elsewhere, off without a flag client or when the load
  fails). Each user's answer is kept for a minute (ten seconds after a
  failed load), because every load is a billed remote PostHog call. With it,
  `SetEntityProperty` stores a date without a time at 00:00 UTC of the date
  as written, whatever offset it was written with, and asks only when that
  changes the value. Its description, which every user sees, says to send
  midnight in the user's zone, which names the right day with the rollout
  on or off. The import, the task date firings and project-template
  application read the same port.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Docs: `README.md`
