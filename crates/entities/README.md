# crates/entities

## What it is

Entities and sharing: entity access checks and their stores, sharing and permission grants, roles, access requests, the entity registry, foreign entities, entity mutations, favorites and frecency.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`access/access_requests`](access/access_requests/AGENTS.md) | Owns initial access requests and upgrades, owner review, and direct user grants for supported shared entities. |
| [`access/access_requests/core`](access/access_requests/core/AGENTS.md) (package `access_requests_core`) | Part of `access_requests`: the domain: models, ports and services. No I/O. |
| [`access/access_requests/inbound`](access/access_requests/inbound/AGENTS.md) (package `access_requests_inbound`) | Part of `access_requests`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`access/access_requests/outbound`](access/access_requests/outbound/AGENTS.md) (package `access_requests_outbound`) | Part of `access_requests`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`access/entity_access`](access/entity_access/AGENTS.md) | Shared infrastructure used across nearly every feature: entity access control for cloud storage, checking a user's or bot's access level to any entity (documents, chats … |
| [`access/entity_access/core`](access/entity_access/core/AGENTS.md) (package `entity_access_core`) | Part of `entity_access`: the domain: models, ports and services. No I/O. |
| [`access/entity_access/inbound`](access/entity_access/inbound/AGENTS.md) (package `entity_access_inbound`) | Part of `entity_access`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`access/entity_access/outbound`](access/entity_access/outbound/AGENTS.md) (package `entity_access_outbound`) | Part of `entity_access`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`access/entity_access_db_utils`](access/entity_access_db_utils/AGENTS.md) | Shared infrastructure backing entity access across every feature: transactional helpers for the shared `entity_access` table — insert grant rows, and the … |
| [`access/entity_access_management`](access/entity_access_management/AGENTS.md) | Shared infrastructure backing entity access, mainly for the Projects feature: manages `entity_access` row updates triggered by entity lifecycle events — adding/removing … |
| [`access/entity_access_management/core`](access/entity_access_management/core/AGENTS.md) (package `entity_access_management_core`) | Part of `entity_access_management`: the domain: models, ports and services. No I/O. |
| [`access/entity_access_management/outbound`](access/entity_access_management/outbound/AGENTS.md) (package `entity_access_management_outbound`) | Part of `entity_access_management`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`access/roles_and_permissions`](access/roles_and_permissions/) | Part of shared infrastructure. |
| [`access/roles_and_permissions/core`](access/roles_and_permissions/core/AGENTS.md) (package `roles_and_permissions_core`) | Part of `roles_and_permissions`: the domain: models, ports and services. No I/O. |
| [`access/roles_and_permissions/outbound`](access/roles_and_permissions/outbound/AGENTS.md) (package `roles_and_permissions_outbound`) | Part of `roles_and_permissions`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`access/share_permission_db_utils`](access/share_permission_db_utils/AGENTS.md) | Part of shared infrastructure (sharing and permissions). |
| [`entity_mutation`](entity_mutation/) | Shared infrastructure used across every entity-owning feature: the canonical mutation vocabulary (`rename`, `move`, `trash`, `restore`, `duplicate`, `permanently … |
| [`entity_mutation/core`](entity_mutation/core/) (package `entity_mutation_core`) | Part of `entity_mutation`: the domain: models, ports and services. No I/O. |
| [`favorites`](favorites/AGENTS.md) | Backs favoriting/pinning across Macro surfaces (sidebar, Home/Soup): user- and team-scoped ordered collections of entities, following the hexagonal architecture pattern. |
| [`favorites/core`](favorites/core/AGENTS.md) (package `favorites_core`) | Part of `favorites`: the domain: models, ports and services. No I/O. |
| [`favorites/inbound`](favorites/inbound/AGENTS.md) (package `favorites_inbound`) | Part of `favorites`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`favorites/outbound`](favorites/outbound/AGENTS.md) (package `favorites_outbound`) | Part of `favorites`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`foreign_entity`](foreign_entity/AGENTS.md) | Shared infrastructure used across many product features (GitHub PRs, Soup, documents, memory, AI tools): generic CRUD storage for records sourced from a third-party … |
| [`foreign_entity/core`](foreign_entity/core/AGENTS.md) (package `foreign_entity_core`) | Part of `foreign_entity`: the domain: models, ports and services. No I/O. |
| [`foreign_entity/inbound`](foreign_entity/inbound/AGENTS.md) (package `foreign_entity_inbound`) | Part of `foreign_entity`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`foreign_entity/outbound`](foreign_entity/outbound/AGENTS.md) (package `foreign_entity_outbound`) | Part of `foreign_entity`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`frecency`](frecency/AGENTS.md) | The frecency family's entry point: re-exports `frecency_core`, `frecency_inbound` and `frecency_outbound` as `domain`, `inbound` and `outbound`. |
| [`frecency/core`](frecency/core/AGENTS.md) (package `frecency_core`) | Shared infrastructure for Search/Soup ranking and other item lists: frecency (frequency + recency) scoring. |
| [`frecency/inbound`](frecency/inbound/AGENTS.md) (package `frecency_inbound`) | Part of frecency scoring: the polling worker that periodically drives `frecency_core`'s event aggregator and persists aggregate scores. |
| [`frecency/outbound`](frecency/outbound/AGENTS.md) (package `frecency_outbound`) | Part of frecency scoring: the adapters behind `frecency_core`'s ports. |
| [`registry/entity_registry`](registry/entity_registry/AGENTS.md) | Shared infrastructure used across every owned-entity feature: the owning crate for the `entity` table, recording one owner per in-scope resource, plus the owner-grant … |
| [`registry/entity_registry/core`](registry/entity_registry/core/AGENTS.md) (package `entity_registry_core`) | Part of `entity_registry`: the domain: models, ports and services. No I/O. |
| [`registry/entity_registry/inbound`](registry/entity_registry/inbound/AGENTS.md) (package `entity_registry_inbound`) | Part of `entity_registry`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`registry/entity_registry/outbound`](registry/entity_registry/outbound/AGENTS.md) (package `entity_registry_outbound`) | Part of `entity_registry`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`registry/entity_registry_db_utils`](registry/entity_registry_db_utils/AGENTS.md) | Shared infrastructure used across every owned-entity feature: transactional writes to the `entity` table, for callers to run inside their own resource-row transaction. |
| [`registry/shared_entity_registry`](registry/shared_entity_registry/AGENTS.md) |  |

## Recipes

- Add a crate here: create `crates/entities/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
