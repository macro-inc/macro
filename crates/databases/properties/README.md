# Properties crate

This crate owns property definitions, selectable options, entity property values,
persistence ports, service policy, and the HTTP, GraphQL, and tool adapters for
properties. Its broker-aware domain service also produces property mutation events
after successful writes.

## Properties event producer

The events below use schema version 1 and are published to the
`macro.properties` Kafka topic in the standard broker envelope:

```json
{
  "event_id": "<uuidv7>",
  "schema_version": 1,
  "event_type": "<domain>.<action>",
  "metadata": { "...": "typed fields described below" }
}
```

The Kafka record key is not part of this JSON envelope. Every metadata object
includes `actor_user_id`, which is a nullable Macro user ID. It identifies the
authenticated user responsible for the mutation and is `null` for internal,
machine, bot, or unauthenticated callers. In particular, document-deletion
cleanup is an internal call and produces `entity_properties.cleared` with a null
actor. A task status change from a linked GitHub pull request (opened, edited,
commented on, merged, or closed) credits the Macro user linked to the GitHub
account that caused it when that user can edit the task, and is internal
otherwise; either way its `source` names the pull request and GitHub account.
Optional metadata fields are serialized as `null` unless their reused
nested model specifies otherwise.

| Event name | Emitted after | Metadata |
| --- | --- | --- |
| `property.created` | A property definition is persisted. A newly created TAG definition from `ensure_tag_set` also emits this event; the get-existing path does not. | `property_definition_id`, `actor_user_id`, `owner`, `display_name`, `data_type`, `is_multi_select`, `specific_entity_type`, `created_at` |
| `property.deleted` | A property definition is deleted. | `property_definition_id`, `actor_user_id`, `owner`, `display_name`, `data_type` |
| `property_option.created` | An option is added to a SELECT or TAG definition. | `option_id`, `property_definition_id`, `owner` (the definition's owner; omitted on older events), `actor_user_id`, `value`, `color`, `display_order` |
| `property_option.updated` | An option is renamed, recolored, reordered, or moved to another definition by a tag promotion. The metadata is the full post-update state, not a delta, so `property_definition_id` is the definition that owns the option *after* the change. | `option_id`, `property_definition_id`, `owner` (the definition's owner; omitted on older events), `actor_user_id`, `value`, `color`, `display_order` |
| `property_option.deleted` | An option is deleted. `value` is the pre-delete snapshot. | `option_id`, `property_definition_id`, `owner` (omitted on older events), `actor_user_id`, `value` |
| `entity_property.updated` | An entity value is set, replaced, attached with a null value, changed by an option add/remove, or has a deleted option stripped from it. Bulk operations emit one event for each actual `(entity, property_definition)` mutation. | `entity_property_id`, `entity_id`, `entity_type`, `property_definition_id`, `actor_user_id`, `source` (the outside event behind the change; the key is omitted when there is none), `value`, `updated_at` |
| `entity_property.deleted` | One entity-property row is deleted. | `entity_property_id`, `entity_id`, `entity_type`, `property_definition_id`, `actor_user_id` |
| `entity_properties.cleared` | `delete_entity_properties` successfully wipes all property values for an entity, including the document-deletion path. One clear event replaces per-value deletion events for the deleted entity; surviving task dependency endpoints receive canonical `entity_property.updated` events after the cleanup transaction commits. | `entity_id`, `entity_type`, `actor_user_id` |

`entity_property.updated.value` is the complete new value and may be `null` when
the row remains attached without a value. UUID and timestamp fields serialize as
strings.

`attach_entity_property` (a new task's empty pinned fields) attaches a row
without a value only where the entity has none and publishes nothing: no value
changes, and a `null` update would read as a clear.

### Agents in Assignees

A task's or project's Assignees hold at most one agent (a `bot|` user; hosted
teammates are `macro|` users, so people). A write that adds an agent is refused
when the result would hold more than one, or when the writer can't use the
agent (the bots domain's `AgentAssignees` port: system agents that run
sessions, or active agents the person owns or shares through their team).
Writes that add no agent pass, so an entity saved with several agents stays
editable. When a task joins a project, `inherit_project_agent_assignees` adds
the project's agent (the last listed, for a project saved with several) only if
the task holds no agent, under the property's locks in one transaction, and
publishes `entity_property.updated` with `inherited_from_project`; a task with
an agent publishes nothing. A project's own Assignees change touches no task.
Every host that builds the service calls `with_agent_assignees`; without it,
a write that adds an agent fails closed (`service_impl/agent_assignees.rs`).

### Keys and ordering

Keys are exact, bare ID strings with no domain prefix:

- Definition and option records use the bare `property_definition_id` UUID, for
  example `3f6f8b0a-6f9f-4a3f-9c3a-2b1e5d4c7a90`, not
  `property|3f6f8b0a-6f9f-4a3f-9c3a-2b1e5d4c7a90`.
- Entity-property records use the bare `entity_id` string, not an
  `entity|<id>` or `<entity_type>|<id>` value.

Definition creation, its option mutations, and definition deletion therefore
retain per-definition ordering. All property value mutations for one entity
retain per-entity ordering, even when they concern different definitions.

There is no ordering guarantee between definition-keyed records and
entity-keyed records. A consumer may observe an `entity_property.updated`
referencing a definition before or after that definition's lifecycle event.
There is likewise no ordering guarantee across different definition IDs or
across different entity IDs.

## Wire representations

The event types directly reuse `DataType`, `EntityType`, `PropertyOwner`,
`PropertyValue`, and `PropertyOptionValue` from `properties_types`. Their serde
representations are public wire-contract dependencies. Changes to those model
representations must therefore be treated as changes to the Kafka contract, not
as crate-internal refactors.

The current representations include:

- `DataType` and `EntityType` as `SCREAMING_SNAKE_CASE` strings, such as
  `"SELECT_STRING"`, `"TAG"`, `"DOCUMENT"`, and `"TASK"`.
- `PropertyOwner` as an internally tagged object:
  `{"scope":"user","user_id":"macro|user@example.com"}`,
  `{"scope":"team","team_id":"<uuid>"}`, or `{"scope":"system"}`.
- `PropertyOptionValue` as `{"type":"string","value":"..."}` or
  `{"type":"number","value":42.5}`.
- `PropertyValue` as a `type`/`value` object. Its type names are `Boolean`,
  `Number`, `String`, `Date`, `SelectOption`, `EntityReference`, and `Link`.
  Select options, entity references, and links use arrays as defined by
  `properties_types`, including for single-select values.

Consumers should use these exact representations rather than independently
normalizing enum names or tagged-union shapes.

## Sanitization and data handling

Payloads intentionally contain property metadata and complete property values.
Property display names, string option values, string property values, and link
values can contain user-authored text. `actor_user_id`, user-scoped
`owner.user_id`, and user entity references such as task assignees can contain
Macro user IDs serialized as `macro|<email address>` and must be handled as
personal data.

The producer does not redact those contract fields. Its sanitization boundary
excludes document and message content, authentication material, secrets, and
billing identifiers; it does not make property names, options, values, entity
references, or actor identities non-sensitive. Consumers must apply storage,
logging, and access controls appropriate for PII and user-authored values.

## Implied mutations and known gaps

Definition and option deletion have effects beyond the single event:

- `property.deleted` implies removal of every option and every entity-property
  value under that definition. The database cascade does not emit
  `property_option.deleted` or per-entity deletion events.
- `property_option.deleted` (single delete and option-set replace) is followed
  by one `entity_property.updated` per entity value the option was stripped
  from, including a value left empty. A database column's option delete
  reports through the `databases` change events instead.

Consumers maintaining derived state must apply these implications. Definition
and entity records use different keys, so the lack of cross-key ordering also
applies while handling these cascades.

Sharing a personal label with a team (`POST /properties/tags/promote` and
`POST /properties/tags/merge`) moves entity values between two TAG definitions
in one transaction, and reports that as a label event plus one
`entity_property.updated` per retagged entity:

- A promotion keeps the option id and emits `property_option.updated` whose
  `property_definition_id` is the *team* definition. An option changing its
  owning definition is the only case where that field moves; consumers keyed on
  the previous definition must re-read rather than assume it is stable.
- A merge emits `property_option.deleted` for the retired personal option.
- Both emit one `entity_property.updated` per affected entity, carrying the
  entity's team-definition row. There is no event for the personal-definition
  row the option was stripped from; the entity event is enough for consumers
  that rebuild an entity's whole property set (`soup_realtime_inbound` and the search
  properties indexer both do).

Parent Task and Subtasks writes update reciprocal task relationships in the
same transaction. Version 1 emits `entity_property.updated` only for the entity
targeted by the API call; it omits a separate event for each reciprocally
updated task.

Generic bulk option deltas (`POST /properties/entities/{entity_type}/{entity_id}/options/bulk`
and `POST /properties/options/bulk`) reject Depends On and Blocking as a whole,
even for removals or an empty entity list. HTTP 400 returns plain text starting
`DEPENDENCY_OPTION_DELTA_UNSUPPORTED:`. Use
`PUT /properties/entities/{entity_type}/{entity_id}/{property_id}` with
`add_ids` / `remove_ids` instead so graph writes authorize every changed endpoint.
Ordinary tag option deltas are unchanged.

Depends On and Blocking are reciprocal task-only system properties. Indexed
`task_dependency_edges` and their JSON assignments change in one transaction;
foreign-key cleanup removes references from surviving tasks. Writers require
Edit on the task being blocked and View on newly added blockers. Removing
Blocked by references needs only Edit on the blocked task, including when the
removed blocker is hidden. Blocking requires bulk Edit on changed dependents.
Nonexistent legacy desired task IDs are dropped before endpoint authorization;
existing non-task references remain invalid. Permission-service faults remain
separate from typed endpoint denials.
A view-only primary blocker uses `set_task_blocking_with_effects`; ordinary
property setters remain Edit-only. Retained inaccessible references do not block
unrelated edits. The transaction still locks
the source and all old/new endpoints and compares the complete expected snapshot for legacy replacements.
Modern `add_ids` / `remove_ids` writes authorize only requested changes, lock
current and requested endpoints, and apply changes to current edges without
replacing concurrent unrelated links. Transactional before/after receipts retain
reciprocal effects. Both REST and GraphQL retain legacy `value` replacements;
`setTaskProperty` returns the affected states for delta writes too. Self-dependencies and direct two-task cycles have typed errors; longer cycles
remain allowed so each request uses bounded reverse-edge probes rather than a
tenant-sized recursive walk. Edits accept up to 1,000 references and have a
transaction deadline. Statement-level transition tables rebuild each changed
endpoint once; unique-key lookup fences keep stale statistics from scanning all
task assignments. Canonical before/after receipts publish property events for
both endpoints, including removals, keeping search indexing and realtime current.
The request-scoped GraphQL loader batches facts, and `setTaskProperty` returns
normalized affected states. Status and lifecycle events refresh related tasks
through independently authorized, batched realtime patches.

A task remains blocked until every non-deleted prerequisite has Status Completed
or Canceled. Settings → Blocks → Tasks shows personal completion policy and,
for team members, a separate team policy. Both default false. Owners and admins
edit team policy; members read it. Users always control their personal policy.
The task catalog binding pins the personal, team, or system controller at task
creation. A personal task uses only its bound user setting; a team task uses only
its bound team setting. Sharing, membership, numbering, and recipient teams do not
change the controller after creation. Missing or deleted controllers default false
without changing scope. Blocked completion without a binding is refused; unblocked
legacy task creation can proceed before its binding is captured. Admission takes a
nonwaiting share lock on the controller and returns a retryable conflict during a
concurrent policy toggle. GraphQL, REST, tools, and direct Status writers share
this atomic storage guard. Dependency reads expose the pinned policy to status
controls. Unavailable blocker details require their own access receipt and remain
hidden.

`resolve_task_completion_policy` supplies the policy decision for both reads and
locked admission.

Each Status row stores its selected option's group and source next to the value
(`entity_properties.status_option_group`, `status_source_option_id`). Status is
single-select, so these are the first selected option's; a row selecting none
stores neither. Every Rust writer sets them in the statement that writes the
value (`properties_outbound::status_facts`), including the system properties
writes, the option-delete cleanup (`refresh_status_facts`) and Status option
add/remove, which Rust edits as a locked read-modify-write. Completed, closed and
open checks and Soup's completion columns compare the stored group, so
every catalog's options complete and close like the system ones without reading
`property_options`. Code that changes an option's group or source calls
`refresh_option_status_facts` in the same transaction. No trigger computes them:
a Status write that skips `status_facts` stores stale facts. The completion guard
(`task_completion_guard`) and `task_open_blockers` still read the selected option
(`task_status_is_completed`, `task_status_is_closed`) until pods on the release
before the stored facts are gone.

A Status write that names a system option (`StatusOption` ids) is stored as
the task's own catalog option: `status_facts::task_catalog_status_option` picks
the active copy whose `source_option_id` is that option, else the first active
option in display order with its group. A write by name (agent tool, imports)
resolves through `status_facts::task_catalog_status_option_by_name`:
case-insensitive, spaces and underscores alike, against the catalog's active
options (built-in copies and custom ones), then the system options mapped as
above; an unknown name is a validation error. The path is deprecated
(`system_properties_core::legacy_status_write`); its span and
`tasks.status.legacy_writes` counter show who still uses it. An option from
another catalog (a template captured elsewhere) maps the same way, uncounted; a
catalog without the status falls back to the system catalog's.

Readers get the selected options' group, owner and `source_option_id` with the value
(GraphQL `GraphqlSelectOptionPropertyValue.selectedOptions`), never from a global
option list: reads take them from the options attached to the property, and a
Status write returns the option row it stored.

Entity reads attach each definition's unowned options, the viewer's own and their
teams' when the read has a viewer, and every option the read entities select
(`get_entity_read_options_batch`), never other catalogs' unselected options, so a
read does not grow with the number of catalogs. Soup sorts and groups by a select
property by reading each selected option by its key. Grouping puts a catalog copy
under the built-in it was copied from, ordered as the built-in is; a custom status
is a group of its own.

A filter on a system Status option also matches its catalog copies: Soup and
frecency match `values->'value' ?| ids OR status_source_option_id = ANY(ids)` on
the row alone. The search index and Soup's `status_option_ids` carry each copy's
stored source next to its own id, and the index's `status_categories` is the
stored group. A filter on a copy also matches a task of the copy's catalog still
on the built-in it copies (one binding and one option probe per candidate).

Status catalogs are edited through `properties_core::status_options`
(`/properties/status_options`, flag `enable-custom-task-statuses`): personal by
their owner, team by a team owner or admin. Custom options have no
`source_option_id`, their group never changes, and a catalog holds at most 50 active
ones. Archiving sets `archived_at`: the row stays on values that hold it, pickers
stop offering it, and a catalog keeps one active Unstarted and one Completed status.
Archived names still occupy the unique name index. Writes per catalog serialize on
an advisory lock; a create carries its id, so a retry returns the same row.

A catalog switches to its own copies of the built-ins on its first edit of one
(rename, recolor, reorder or archive; `team_id` names a team's catalog): the edit
copies every built-in into the catalog in its transaction, under the catalog's
lock, edits the copy, and queues one `status_catalog_repoints` row
(`status_catalogs`). The document storage service's worker moves the catalog's
tasks to the copies in batches of 50, retrying with a backoff, and deletes the row.
Until then nothing waits: entity reads, the search payload and Soup's
`status_option_ids` show a task's built-in as its catalog's copy
(`status_catalogs::show_catalog_copies`), and Status writes already store the copy.
A binding's catalog is its user's when `scope_kind` is personal and its team's when
team, whatever else the row names; readers probe the copy by that owner's full key.
Tasks without a catalog binding stay on the built-ins. The `status_catalog_switch`
CLI still switches catalogs in bulk.

`PgTaskSettingsRepository::update_in_transaction` persists personal or team policy
inside a caller-owned transaction for atomic catalog saves. Callers supply
SERIALIZABLE isolation, statement and lock timeouts, and domain/program
authorization before writing; they commit or roll back the transaction. The SQL
still checks the selected team membership and owner/admin role at write time.
The existing settings patch retains its own isolation, timeouts, and commit.

There is no `property.updated` event because no endpoint currently edits a
property definition. A future definition-edit operation can add that event as a
forward-compatible enum variant. TAG definition creation uses
`property.created`; there is no separate `tag_set.created` event.

The `soup_realtime_inbound` consumer subscribes to `macro.properties`. It maps entity
property updates, deletions, and clears to updated Soup entities and fans them
out to every current accessor. Task property entities map to their document
representation. Definition and option lifecycle events remain ignored because
they do not identify every affected entity.

## Producer composition

The document storage service (DSS) is the broker-aware production composition.
Its shared `PropertiesServiceImpl` publishes for DSS REST and GraphQL writes,
task-property adapter writes, and document-deletion cleanup.

`PropertiesServiceImpl` defaults to `NoopMacroEventBroker` when a composition
does not call `with_event_broker`. The following composition sites retain that
no-op default and do not publish property events:

- `crates/databases/properties_service/src/api/context.rs` omits the broker generic from
  its concrete `PropertiesService` alias.
- `crates/ai/primitives/agent_tools/src/tool_context.rs` builds `ToolPropertiesService` over
  `MaybeToolEventBroker`. Hosts that call `build_properties_service_with_broker`
  publish; `build_properties_service` uses the no-op variant, so writes through
  hosts that build it that way (no Kafka configured) do not publish.

These are explicit producer coverage boundaries, not fallback delivery paths.

## Delivery semantics and compatibility

Publication is scheduled after the relevant database mutation commits and is
fire-and-forget. Scheduling or Kafka publication failure is logged without
rolling back the mutation or failing an otherwise successful request. There is
no transactional outbox and no retry coupling persistence to publication.
Producer delivery is therefore at-most-once relative to mutations: a committed
mutation can have no corresponding event.

Kafka consumers commonly receive at-least-once delivery when they commit an
offset only after successful processing. Consumers must be idempotent under
redelivery and downstream retries. They can use `event_id` for deduplication and
should make full-state updates and deletion implications safe to apply more than
once. Consumers requiring strong consistency must reconcile against the source
API or database because the producer cannot guarantee an event for every
commit.

Consumers must check `schema_version` before interpreting a known event. Every
event documented here currently uses version 1. To remain forward compatible,
consumers must tolerate unknown `event_type` values and ignore unknown metadata
fields; additive event variants and fields do not require a version change.

## Rollout

Provision `macro.properties` before or alongside deploying DSS. Deploy the
Kafka cluster stack so it consumes the regenerated
`.github/kafka-cluster-topics.json`, then deploy DSS in the same release or
afterward. If DSS starts producing before the topic is available, mutations
still succeed but events may be lost under the at-most-once contract.
