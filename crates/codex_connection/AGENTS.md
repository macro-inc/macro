# codex_connection

Role model for `pattern-connected-accounts`; keep it exemplary, change the skill when you change the shape.

Owner-bound Codex OAuth connections: durable device login and KMS
envelope-encrypted credential storage and rotation for hosted Codex sessions.
The cloud-task client and ACP session live in `crates/codex_cloud_agents`.

- `ConnectionError` variants never carry credentials or provider response
  bodies; don't add an error case that does.
- `#![deny(missing_docs)]` applies to every public item.
