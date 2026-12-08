# crates/databases

Databases and their neighbours: the database domain, the SQL engine (`database_sql_engine`, also built to wasm for the browser) and its Postgres runner (`database_sql_runner`), webhooks, forms, custom properties and system properties, saved views, and CRM, which is built on databases.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`crm`](crm/AGENTS.md), [`database_sql/database_sql_engine`](database_sql/database_sql_engine/AGENTS.md), [`database_sql/database_sql_runner`](database_sql/database_sql_runner/AGENTS.md), [`database_sql/database_sql_wasm`](database_sql/database_sql_wasm/AGENTS.md), [`database_webhooks`](database_webhooks/AGENTS.md), [`databases`](databases/AGENTS.md), [`forms`](forms/AGENTS.md), [`properties`](properties/AGENTS.md), [`properties_service`](properties_service/AGENTS.md), [`saved_views`](saved_views/AGENTS.md), [`system_properties`](system_properties/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
