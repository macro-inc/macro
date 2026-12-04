# codex_cloud_agents

Codex cloud transport and ACP conversations: the OpenAI cloud-task client and
the ACP adapter shared by the `codex-acp` binary and `codex_connection`'s
hosted sessions. Owner-bound connection storage and KMS encryption live in
`crates/codex_connection`, not here.

## Gotchas

- `postgres_journal` compiles only under the `postgres` feature, which pulls
  in `agent_session` and `sqlx`; never add a plain `sqlx` dependency outside
  that feature gate.

## Checks

- `cargo test -p codex_cloud_agents --features postgres` (`SQLX_OFFLINE`
  unset) for the Postgres journal.
