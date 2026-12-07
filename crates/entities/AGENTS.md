# crates/entities

Entities and sharing: entity access checks and their stores, sharing and permission grants, roles, access requests, the entity registry, foreign entities, entity mutations, favorites and frecency.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`access/access_requests`](access/access_requests/AGENTS.md), [`access/entity_access`](access/entity_access/AGENTS.md), [`access/entity_access_db_utils`](access/entity_access_db_utils/AGENTS.md), [`access/entity_access_management`](access/entity_access_management/AGENTS.md), [`access/roles_and_permissions`](access/roles_and_permissions/), [`access/share_permission_db_utils`](access/share_permission_db_utils/AGENTS.md), [`entity_mutation`](entity_mutation/), [`favorites`](favorites/AGENTS.md), [`foreign_entity`](foreign_entity/AGENTS.md), [`frecency`](frecency/AGENTS.md), [`registry/entity_registry`](registry/entity_registry/AGENTS.md), [`registry/entity_registry_db_utils`](registry/entity_registry_db_utils/AGENTS.md), [`registry/shared_entity_registry`](registry/shared_entity_registry/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
