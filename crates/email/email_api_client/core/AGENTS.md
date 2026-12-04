# email_api_client_core

Part of the Email feature: the provider-neutral half of email provider integrations. It holds the vocabulary (`Message`, `Contact`, `SyncCursor`, `SendRequest`, token/rate-limit errors), the capability ports adapters implement, and the orchestration over them. The Gmail and Microsoft Graph adapters are `crates/email/email_api_client/outbound`. Family guide: [`email_api_client`](../AGENTS.md).

## Map

- `models`: Provider-neutral values exchanged across email API boundaries.
- `ports`: Capability-oriented provider and infrastructure ports.
- `service`: Provider-neutral email API orchestration.
- `request_count`: Counts provider requests made inside one unit of work.

Details: [README.md](README.md).
