---
name: pattern-collab-surface
description: "How collaborative markdown inside a feature is done here — collab surfaces with their own Loro session, owned by a parent entity that decides naming, sharing, authorization and lifecycle. Load before adding notes, descriptions or other collaborative markdown to a feature, or a new collab surface parent type."
---

# Collab surface pattern

Use collab surfaces for collaborative markdown within a feature. Each surface
has its own Loro session in sync-service and can exist without a `Document` row.
The surface is a child resource of an app entity: product names, owners, sharing,
and discovery belong to the parent.

## Role model

`crates/projects/initiative_description`: a parent domain that owns its surface through
`OwnedSurfaceService`, chooses the surface id, and authorizes callers before
touching content. `crates/databases/forms` shows a larger parent.

## Choose the entry point

- **A field managed by its parent domain**, such as an initiative description:
  use `OwnedSurfaceService` through the feature's domain port. The owning domain
  authorizes callers and chooses the surface id before calling
  `ensure_owned_surface`, `owned_surface_markdown`, or `retire_surface`.
- **A surface managed through the public API**, such as a channel's shared input:
  use `CollabSurfaceService` with an access receipt for the parent. Surface reads,
  connection tokens, and deletion derive their permissions from that parent.

Check `surface_ownership` and the parent's access resolution when adding a new
parent type. Parents marked `ParentDomain` use their domain's creation and
retirement paths; the public API still provides connection tokens. Keep the
trusted `OwnedSurfaceService` behind domain authorization, with adapters supplied
by the composition root.

## Keep content and lifecycle with their owners

- The Loro session is the source of truth for content. `collab_surfaces` records
  the id, parent, initialization state, timestamps, and soft deletion.
- Use application-generated UUIDv7 ids and the service's ensure operation. It
  handles namespace collisions and retries initialization from `pending` to
  `ready`. The id also names the sync session and must never be recycled.
- Initial markdown seeds a new session. Ensuring an existing surface preserves
  its content; subsequent edits go through the collaborative session.
- Wire retirement into the owning feature's cleanup. The parent reference is
  polymorphic and has no foreign-key cascade. Retirement blocks new connection
  tokens; it does not reclaim the sync-service session.

Read the [domain ports](../../../crates/documents/collab_surface/core/src/ports.rs) and
[parent policy](../../../crates/documents/collab_surface/core/src/models.rs) before wiring
a consumer. The [initiative adapter](../../../crates/projects/initiative_description/src/lib.rs)
shows how a feature reuses the service through its own domain port.
