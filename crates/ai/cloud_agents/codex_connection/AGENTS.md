# codex_connection

Owner-bound Codex OAuth connections: durable device login and KMS
envelope-encrypted credential storage and rotation for hosted Codex sessions.
The cloud-task client and ACP session live in `crates/ai/cloud_agents/codex_cloud_agents`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

- `ConnectionError` variants never carry credentials or provider response
  bodies; don't add an error case that does.
- `#![deny(missing_docs)]` applies to every public item.
