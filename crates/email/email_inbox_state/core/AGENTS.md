# email_inbox_state_core

The per-inbox state ports. No I/O. Family guide: [`email_inbox_state`](../AGENTS.md).

## Map

- `InboxSettingsStore` (`lib.rs`): patches an inbox's settings.
- `SyncTokenStore` (`lib.rs`): reads and replaces an inbox's contacts sync tokens.
