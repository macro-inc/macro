# entity_access_core

The domain: models, ports and services. No I/O. Family guide: [`entity_access`](../AGENTS.md).

## Map

- `models`: Domain models for entity access.
- `ports`: Port definitions for entity access.
- `preview`: Which found items a batch preview may describe (read policy, owner first).
- `service`: Entity access service implementation.
- `telemetry`: Trace facts about access checks, for callers to record on their own spans without threading them through every…
- `explain`: Explain how a user can reach an entity.
- `receipts`: Receipt construction from authenticated facts and resolved permissions.

## Boundaries

- Disable `entity_access_management_types` defaults in core; within the family,
  only outbound enables its `db` feature.
- `src/receipts.rs` owns fixed internal-service permission representations and
  recorded-owner comparison/minting. Preserve the historical generic-marker
  bypass only for these paths; ordinary resolved permissions use `try_new`.
- Use checked construction as the sole requirement evaluation for each resolved
  grant; keep the public-form View precheck before its lookup.
- Keep feed history resolution and panel history expansion distinct: panels
  authorize the requested current id before expanding `MergedCrmIds` sources.
