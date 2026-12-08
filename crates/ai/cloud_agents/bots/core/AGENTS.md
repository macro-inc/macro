# bots_core

The domain: models, ports and services. No I/O. Family guide: [`bots`](../AGENTS.md).

## Map

- `assignee_agents`: The agents a person may assign to a task or project, behind properties' `AgentAssignees` port.
- `events`: Bot lifecycle event contracts.
- `models`: Bot domain models.
- `ports`: Bot ports.
- `profile_fanout`: Pushes changed bot profiles to the people who see them.
- `service`: Bot service.
- `tokens`: Bot token generation utilities.
