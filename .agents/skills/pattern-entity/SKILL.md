---
name: pattern-entity
description: "How a first-class item (document, task, form, CRM pipeline, initiative, database) is built here — an EntityType variant, a domain crate with one wiring.rs, entity_access grants, entity_mutation lifecycle, events and activity, and the registrations the compiler does not find. Load before adding an entity type, giving an existing one a new capability (Soup, properties, discussions, mentions, search, favorites), or deleting one."
---

# Entity pattern

An entity is an item with its own id, access grants and lifecycle. The type is
one `EntityType` variant (`entity_kind`), stored as its `snake_case` string in
`entity_access.entity_type`. Behaviour lives in one domain crate per kind. Every
other system (access, rename/trash/delete, activity, Soup, mentions, search,
AI tools, the web) learns the kind through its own registration. The compiler
finds the exhaustive ones. Allow-lists, `_ =>` arms, SQL CHECKs and string
unions silently accept a missing kind, and every launch so far missed one.
The step-by-step list is [add-entity.md](../../../docs/guides/add-entity.md);
this skill is the shape and the judgement calls.

## Role model

`crates/databases/forms` (Forms, `EntityType::Form`). It is the newest end-to-end kind:
hexagonal domain crate, one `outbound/src/wiring.rs` every host builds from,
`core/src/entity_mutation.rs` implementing the `entity_mutation` capability
traits, `core/src/events.rs` + `core/src/activity.rs`, an `AFTER DELETE` grant
cleanup trigger, `form_access.rs` in `entity_access`, AI tools, an SDK entity
and an agent guide page. `rg -l "EntityType::Form|'form'"` is the real
checklist of places a kind registers.

Don't copy from it: the table name `forms` (new kinds use `<kind>_entities`,
as `crm_pipeline_entities` does), and its absence from `deleted_item_poller`
(its trash is never emptied).

Anti-examples, each fixed or still open:
- **Initiatives** (`crates/projects/project`): a hand-written delete route instead
  of `entity_mutation`, a purge reimplemented in raw SQL that lost content on
  failure, no grant cleanup trigger, and a column dropped without a
  compatibility step.
- **Databases' app-entity split** dropped columns the deployed binary still
  read.

## How we do it

- **Scope first.** Decide each capability up front (Soup kind or own catalog,
  properties, discussions, channel sharing, search, favorites, collab surface)
  and write it in the PR description. The optional steps fail silently.
- **Type.** Add the `EntityType` variant and fix every exhaustive match it
  breaks with a real decision. Never add `_ =>` to make it compile. Decide
  `RegisteredEntityType` (`entity_registry`) explicitly.
- **Storage.** A plural `<kind>_entities` table (identity, name, owner,
  timestamps, `trashed_at`), plus an `AFTER DELETE` trigger that removes the
  kind's `entity_access` rows, since nothing has a foreign key to it. Enum
  values and CHECK widenings get their own migrations
  ([pattern-sqlx](../pattern-sqlx/SKILL.md)).
- **Domain family.** `crates/<group>/<kind>` with `core/`, `inbound/` and
  `outbound/` packages and one `outbound/src/wiring.rs`
  ([pattern-hex](../pattern-hex/SKILL.md)). Every host
  (`document_storage_service`, the agent harness, MCP) calls that function.
  Hosts built separately have drifted, wiring no-op event brokers and
  pointing tools at the wrong service.
- **Access.** `get_<kind>_access` in `entity_access`, plus an extractor, plus
  the three runtime arms in its service (`get_optimized_access`,
  `get_users_by_entity`, `get_team_scope_permission`)
  ([pattern-permissions](../pattern-permissions/SKILL.md)). Return the
  caller's effective access level from the receipt; sharing changes are
  owner-only.
- **Lifecycle.** Implement `RenameEntity`, `TrashEntity`, `RestoreEntity`,
  `DeleteEntityPermanently` from `entity_mutation` in the domain crate. Purge
  owned documents through the documents domain and owned surfaces through
  `OwnedSurfaceService`. Add the kind to `deleted_item_poller`.
- **Events and activity.** A topic in `macro_event_topics`, serde-tagged
  events with attribution, an exhaustive `ActivitySource`. Recent is built
  from activity ([pattern-queues](../pattern-queues/SKILL.md)).
- **Lists.** Either a Soup kind (opt-in filter, by-ids SQL, realtime patches)
  or an own catalog merged into Drive. Say which in the PR
  ([pattern-graphql](../pattern-graphql/SKILL.md)). Read-after-create loads
  from the primary.
- **Mentions.** Four vocabularies must agree (lexical-core, messages,
  channels, prompt). Channel `grant_level` defaults any kind to View.
- **Capabilities on top.** Collaborative markdown:
  [pattern-collab-surface](../pattern-collab-surface/SKILL.md). Reusable
  table storage: [pattern-database](../pattern-database/SKILL.md). AI
  attachments: [pattern-attachment](../pattern-attachment/SKILL.md). Tools:
  [pattern-ai-tool](../pattern-ai-tool/SKILL.md). Notifications:
  [pattern-notifications](../pattern-notifications/SKILL.md).
- **Ship in layers:** type and access, then domain and lifecycle, then
  properties and GraphQL, then discussions, activity, AI tools, the frontend
  ([add-block.md](../../../docs/guides/add-block.md)), behind a
  [feature flag](../pattern-feature-flags/SKILL.md).

## Rules

- FE-31, FE-35 in `.agents/rules/web/` and ast-grep `ts-no-item-type-cast`,
  `ts-exhaustive-boundary-fallback` (and `tsx-` twins): parse wire kinds,
  exhaustive matches with a fallback for unknown kinds.
- CS-23, CS-27 in [`rust/architecture.md`](../../rules/rust/architecture.md):
  a new crate, and only the owner touches its tables.
- [Observability](../../rules/observability.md): spans carry entity ids.

## Gotchas

- `entity_access`'s `get_optimized_access` ends in `unreachable!`: a missing
  arm panics at runtime. `get_users_by_entity` ends in `BadRequest`, which
  silently breaks notification and realtime audiences.
- `entity_properties`, `favorite` and `entity_access` have no foreign key to
  your table. Clean them up on delete and on a failed create.
- `lexical-core`'s mention mapping ends in `P._ => 'document'`: a missing kind
  becomes a document.
- Migrations deploy before services. Add, migrate readers, remove later.
- Any GraphQL SDL change resets every client's persisted cache.

## Test

`cargo test -p <kind> -p 'entity_access_*' -p 'soup_*' -p complete_graph`
(`SQLX_OFFLINE` unset), then the guide's "Verify locally" list. Grep your
model's spellings and visit every hit outside its own crate. In the browser:
create, share with a user and a team, mention it in a document and a channel,
open it from Cmd+K, trash and restore it, and ask an agent to change it.
