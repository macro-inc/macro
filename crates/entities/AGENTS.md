# crates/entities

Entities and sharing: entity access checks and their stores, sharing and permission grants, roles, access requests, the entity registry, foreign entities, entity mutations, favorites and frecency.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`access_requests`](access_requests/AGENTS.md), [`entity_access`](entity_access/AGENTS.md), [`entity_access_db_utils`](entity_access_db_utils/AGENTS.md), [`entity_access_management`](entity_access_management/AGENTS.md), [`entity_mutation`](entity_mutation/), [`entity_registry`](entity_registry/AGENTS.md), [`entity_registry_db_utils`](entity_registry_db_utils/AGENTS.md), [`favorites`](favorites/AGENTS.md), [`foreign_entity`](foreign_entity/AGENTS.md), [`frecency`](frecency/AGENTS.md), [`roles_and_permissions`](roles_and_permissions/), [`share_permission_db_utils`](share_permission_db_utils/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
