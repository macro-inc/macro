# project_core

The domain: models, ports and services. No I/O. Family guide: [`project`](../AGENTS.md).

## Map

- `activity`: Initiative facts projected into the shared, replay-safe activity model.
- `assignees`: Initiative-owned policy for assignee access grants.
- `events`: Initiative lifecycle facts carried by the shared event broker.
- `history`: Authorized, paginated project history with task references checked at read time.
- `lookup`: Read-only initiative identity boundary for other domains.
- `models`: Domain models for initiatives.
- `ports`: Ports (trait contracts) for the initiative domain.
- `reads`: Project collection and task read contracts.
- `resources`: Owning-domain capabilities used to enrich and clean up initiatives.
- `service`: Initiative service implementation.

## Boundaries

- Domain dependencies use the owning access, activity, and broker core types.
- `schema` activates `macro_user_id/schema` with the model schema derives;
  `toolset` enables the model JsonSchema derives without a tool runtime.
