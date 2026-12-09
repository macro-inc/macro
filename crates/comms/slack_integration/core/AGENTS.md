# slack_integration_core

The domain: models, ports and services. No I/O. Family guide: [`slack_integration`](../AGENTS.md).

## Map

- `models`: Stable import identities, commands and receipts.
- `slack`: Pure Slack export parsing.
- `importer`: Conversation orchestration.
- `maintenance`: Durable publication and recovery policy, independent of the queue transport.
- `ports`: Capability contracts.
- `reference_reconciliation`: Final within-job reference resolution.
- `service`: Administrator use cases.
