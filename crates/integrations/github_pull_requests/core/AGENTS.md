# github_pull_requests_core

The domain: models, ports and services. No I/O. Family guide: [`github_pull_requests`](../AGENTS.md).

## Map

- `broker`: Broker envelopes and the generic publisher over the core broker port.
- `models`: Domain models for GitHub pull request records.
- `events`: Committed pull request facts.
- `ports`: Ports for storing GitHub pull requests.
- `service`: Service implementation for storing GitHub pull requests.

## Boundaries

  no adapter in this family.
- Broker envelopes and the publisher use `macro_event_broker_core` ports.
- Use filter AST types with `item_filters` native defaults disabled.
