# agent_git_core

The domain: models, ports and services. No I/O. Family guide: [`agent_git`](../AGENTS.md).

## Map

- `jobs`: The jobs an agent keeps in its repository, as the dashboard's index reads them.
- `migrations`: Brain migrations (`docs/design/brain-migrations.md`): numbered changes a teammate may make to its own reposito…
- `models`: Domain models for agent workspace repos.
- `ports`: Ports of the agent git domain.
- `profile`: A team admin's edit of what the agent is called or does, committed to the files its invite seeded: the name in…
- `service`: The agent git domain service.
- `template`: The workspace every new repo starts from.
- `voice`: The agent's call voice, committed to its repo as `config/voice.json`, and random default selection from the provider catalog.
- `api`: Wire contract of the internal API, shared by the router and the client.
