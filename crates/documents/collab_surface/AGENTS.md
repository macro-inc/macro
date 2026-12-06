# collab_surface

Stable ids for collaborative markdown surfaces, each backed by its own Loro CRDT
session in sync-service, independent of the `Document` table. Owns the
`collab_surfaces` table, ensure/retire and sync-service connection tokens.
Content lives in sync-service; access derives from the parent entity, which the
owning feature authorizes. Start with the [pattern-collab-surface
skill](../../../.agents/skills/pattern-collab-surface/SKILL.md) and `src/lib.rs`'s
module doc. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p collab_surface_core -p collab_surface_inbound -p collab_surface_outbound` (`SQLX_OFFLINE` unset; MacroDB).

## Gotchas

- Surface ids are application-generated UUIDv7 and name the sync-service
  session; never recycle one, even after retirement.
- Retirement blocks new connection tokens but does not reclaim the sync-service
  session: it is a one-way lifecycle step.
- The parent reference is polymorphic with no FK cascade; wiring retirement
  into the parent feature's own cleanup is the caller's responsibility.
- A new parent type starts at `SurfaceOwnership` in `core/src/models.rs`;
  `crates/projects/initiative_description` shows the consuming-port pattern.
