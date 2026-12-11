# crates/macro_db

## What it is

MacroDB, the main PostgreSQL database: `macro_db_client` owns its migrations
(`macro_db_client/migrations/`) and the shared compile-time-checked queries,
and `macro_db_migrator` embeds those migrations without pulling in the client.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`macro_db_client`](macro_db_client/AGENTS.md) | The database client crate for MacroDB, owning its migrations and most of the compile-time-checked queries used across Rust services. |
| [`macro_db_migrator`](macro_db_migrator/AGENTS.md) | MacroDB's embedded SQLx migrator (`MACRO_DB_MIGRATIONS`), without the database client. |
| [`macro_db_operator`](macro_db_operator/AGENTS.md) | Hosted MacroDB connections for operator CLIs: Secrets Manager URL, RDS target check, pinned CA, safe logging. |

## Gotchas

- The migrations path, `crates/macro_db/macro_db_client/migrations`, is wired
  into CODEOWNERS, `just` recipes, CI actions, Docker, `xtask_local` and every
  `#[sqlx::test(migrations = ...)]`. Moving it means updating all of them.
- Applied migration files never change; see the `sqlx-migration` skill.
