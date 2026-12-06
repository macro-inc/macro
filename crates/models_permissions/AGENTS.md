# models_permissions

Wire models for entity sharing: share permissions (user, team, link), access
levels and the resolved `UserItemAccess`. Deciding access belongs to
`entity_access` and `macro_authorization`.

## Gotchas

- `SharePermissionV2::new` gives a new item no link share under an agent
  session scope that may not share (`agent_correlation::context::may_share`).
- `InitialLinkShare` is the single creation policy for documents, folders and
  initiatives (`EntityDefault` or `Exact(state)`); creators apply it before
  inserting permissions.
