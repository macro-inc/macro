---
description: "Use the workspace's standard Rust crates and their house idioms instead of hand-rolling or adding alternatives."
paths:
  - "crates/**/*.rs"
  - "services/**/*.rs"
  - "tooling/**/*.rs"
  - "**/Cargo.toml"
globs: "crates/**/*.rs,services/**/*.rs,tooling/**/*.rs,**/Cargo.toml"
alwaysApply: false
---

# Rust libraries

Reach for these before writing a helper or adding a dependency, and for the
house crates (`macro_auth`, `macro_cors`, `sqs_worker`, ...) over generic ones.

- **CS-46** Handle errors with `rootcause`. Never add `anyhow` to a crate
  without it; code still on `anyhow` returns early with `bail!`.
- **CS-56** Public errors (domain and adapters) are `thiserror` enums with
  caller-meaningful variants plus `Internal(rootcause::Report)`. Ports expose
  `type Err: std::error::Error + Send + Sync + 'static`; services map adapter
  errors with `rootcause::Report::new(e).into_dynamic()`; binaries return
  `Result<(), rootcause::Report>`. Model: `crates/accounts/user_api_key`.
- **CS-57** No panics outside tests and startup: no `.unwrap()`, `.expect()`,
  `unreachable!`, `panic!`, `todo!`, or unchecked indexing a request, tool call,
  or message can reach; return a typed error, even for "impossible" states. No
  `catch_unwind`, `JoinError` recovery, `Box<dyn Error>`, or `Result<_, String>`.
- **CS-58** Parse text with `nom` (`logos` to tokenize a grammar, as
  `crates/databases/database_sql/database_sql_engine` does), not `split_once` / `strip_prefix` / index scans.
- **CS-59** Enum string forms (CS-11) use `strum` derives (`EnumString`,
  `Display`, `AsRefStr`, `IntoStaticStr`, `EnumIter`) from `strum`, not
  `strum_macros`, with `serialize_all` matching serde's `rename_all`. API DTOs
  are `camelCase`; new enums are internally tagged, `untagged` only for
  backward-compatible input. HTTP schemas are `utoipa::ToSchema`, AI-tool ones
  `schemars::JsonSchema`.
- **CS-60** Async traits are native (`fn x(&self) -> impl Future + Send`);
  `#[async_trait]` only for an object-safe `Arc<dyn Port>`, said in a comment.
- **CS-61** Concurrency uses tokio channels (`mpsc`, `oneshot`, `watch`,
  `broadcast`) and `Notify`. `std::sync::Mutex` unless the guard is held across
  an `.await`, then `tokio::sync::Mutex`. Every spawned background loop takes a
  `CancellationToken` and is tracked by a `TaskTracker`.
- **CS-62** Outbound HTTP builds one `reqwest::Client` with a timeout in the
  adapter's constructor, takes its base URL from `macro_service_urls`, and calls
  `macro_tower_layers::inject_trace_headers` on every request. Never
  `Client::new()` per call or `.unwrap()` the builder.
- **CS-63** Time is `chrono` (`DateTime<Utc>`), `time` only where a dependency
  requires it. New ids are `Uuid::now_v7()` or a newtype's `generate()` (CS-01,
  CS-10), never `new_v4`.
- **CS-64** Statics use `std::sync::LazyLock` / `OnceLock`; literal regexes
  `lazy_regex::regex!`, others a `LazyLock<Regex>`. Never `lazy_static`,
  `once_cell`, or a regex compiled per call.
- **CS-65** Domain-service tests use hand-written fakes of the port; `mockall`
  only for narrow interaction assertions. DB tests use `#[sqlx::test(migrator =
  "MACRO_DB_MIGRATIONS")]`, HTTP doubles `wiremock`, transcripts `insta`.
- **CS-66** Never wait by polling (`yield_now` or `sleep` loops): signal with a
  channel, `Notify`, `watch`, or `Barrier`; tests use `start_paused = true`.
- **CS-67** Dependencies come from root `[workspace.dependencies]` as
  `x = { workspace = true }`; never add one that duplicates an existing choice.
  After a `Cargo.toml` change, run `just rust hakari` and commit
  `crates/workspace-hack`.
