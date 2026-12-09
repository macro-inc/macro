# contacts_core

Part of Contacts: the contact graph, meaning who each user knows, built from message and call activity and explicit relationships. Models, the ports the adapters implement, and `ContactsDomainService`. HTTP and the SQS worker are `crates/comms/contacts/inbound`; the Postgres, SQS and connection gateway adapters are `crates/comms/contacts/outbound`. Family guide: [`contacts`](../AGENTS.md).

## Map

- `backfill`: The list backfill and the legacy-graph audit.
- `list_reads`: The per-viewer rollout of the list-aware directory reads.
- `list_writes`: The rollout gate for list-aware directory messages.
- `models`: Domain models for contact graphs and users.
- `ports`: Port traits defining boundaries between domain and infrastructure.
- `service`: Domain service implementing business logic.

Details: [README.md](README.md).
