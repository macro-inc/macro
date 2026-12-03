# crates/clients

## What it is

Clients, in two kinds:

- Outbound HTTP and SDK clients: clients for Macro's own services (`*_service_client`), for vendors (FusionAuth, Gmail, Loops, Anthropic, OpenSearch, Incus, OpenBao), and the Redis-backed cache client. A client crate holds no domain logic; domain crates implement their ports over it. Layer: `clients`.
- The on-device GraphQL cache that the web app (through wasm) and the Tauri app run: `cache-core`, its storage (`cache-turso`, `turso-opfs`), schema metadata, the wasm shell, the bench and fuzzer, and the `predicate_index` IR. Layer: `client`; they stay wasm-safe and out of hakari's workspace-hack. How it works: [GraphQL cache](../../docs/architecture/graphql-cache.md).

Both layers are in [`.config/layers.toml`](../../.config/layers.toml), which
lists what each may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| `analytics_client` |  |
| [`anthropic`](anthropic/AGENTS.md) | Part of AI: the SDK client for the Anthropic Messages API that the rest of the product's AI surfaces (via `agent`) build requests against, plus an OpenAI-compatible … |
| [`authentication_service_client`](authentication_service_client/AGENTS.md) | Part of shared infrastructure: the typed Rust client other services use to call `authentication_service`'s internal API (users, Google access tokens, AI billing hooks … |
| [`cache-bench`](cache_bench/AGENTS.md) | The repeatable measurement for the client GraphQL cache engine (`cache-core` on `cache-turso`) over production-size datasets. |
| [`cache-core`](cache_core/AGENTS.md) | The normalized GraphQL cache engine: pure, native-tested core shared by every storage backend and host (web, Tauri). |
| [`cache-diff-fuzz`](cache_diff_fuzz/AGENTS.md) | A differential fuzzer that runs the same seeded operations through two builds of the cache and compares responses and tables. |
| [`cache-schema`](cache_schema/AGENTS.md) | Schema metadata (`Schema`) derived from the GraphQL SDL, re-exported as `cache_core::meta`. |
| [`cache-turso`](cache_turso/AGENTS.md) | The Turso storage adapter for `cache-core`: native for tests and Tauri, OPFS-backed on wasm32. |
| [`cache-wasm`](cache_wasm/AGENTS.md) | The browser-only wasm-bindgen shell exposing the cache as a `CacheEngine` JS class to the web worker glue. |
| [`computer_wake_client`](computer_wake_client/AGENTS.md) | Part of agent teammates: the client a service uses to wake the Macro computer that runs an agent teammate, and the wake route's wire types. |
| [`connect_client`](connect_client/AGENTS.md) | A pinned copy of Macro Connect's public Rust client, [upstream source](https://github.com/macro-inc/macro-connect/tree/0814a613fe2d62c2aea6ce34863f7d14830c12df/crates/connect_client) in the private repo macro-inc/macro-connect, at commit `0814a61`. |
| [`connection_gateway_client`](connection_gateway_client/AGENTS.md) | Part of shared infrastructure: the HTTP client for `services/connection_gateway_service`, pushing best-effort realtime messages (invalidation events, channel messages … |
| [`document_storage_service_client`](document_storage_service_client/AGENTS.md) | Shared infrastructure for the Documents feature (and the other entities DSS hosts): a Rust HTTP client for `document_storage_service` (DSS) covering documents, projects … |
| [`email_service_client`](email_service_client/AGENTS.md) | Part of the Email feature: a Rust HTTP client for `email_service` — message/thread lookups by id, thread owner lookup, a user's newest inbox messages read live from the … |
| [`firecracker_host_api`](firecracker_host_api/AGENTS.md) | The REST contract of the Firecracker host agent (`services/firecracker_host_service`) for Macro computers: the requests `hosted_runtimes`' `FirecrackerFleet` sends over mTLS … |
| [`fusionauth`](fusionauth/AGENTS.md) | Backs the Authentication feature: a FusionAuth API client for OAuth/identity-provider login, user management, JWTs, and passwordless/password flows against the … |
| [`gmail_client`](gmail_client/AGENTS.md) | Backs the Email feature's Gmail sync: a thin Gmail API client, `GmailClient`, wrapping per-area modules (messages, threads, labels, filters, history, contacts, watch) … |
| [`lexical_client`](lexical_client/AGENTS.md) | Belongs to Documents: the Rust-side HTTP client for `lexical_service`, plus a parser for Lexical's markdown subset, used by any backend crate that needs to read or … |
| `loops_client` |  |
| [`macro_cache_client`](macro_cache_client/AGENTS.md) | Belongs to shared infrastructure (authentication): Redis-backed rate limiters for auth-adjacent flows, one module per limited action, each gated behind its own Cargo … |
| `macro_redis` |  |
| [`macro_sha_count_client`](macro_sha_count_client/AGENTS.md) | Part of document/file storage. |
| [`openbao_client`](openbao_client/AGENTS.md) | Typed OpenBao 2.7.2 client for the Passwords provider. |
| [`opensearch_client`](opensearch_client/AGENTS.md) | Part of the Search feature. |
| [`opensearch_query_builder`](opensearch_query_builder/AGENTS.md) | Part of the Search feature. |
| [`predicate_index`](predicate_index/AGENTS.md) | The storage-neutral predicate-index IR (package `predicate-index`) that Soup filters compile into and the cache evaluates. |
| [`search_service_client`](search_service_client/AGENTS.md) | Part of the Search feature. |
| [`static_file_service_client`](static_file_service_client/AGENTS.md) | Shared infrastructure for attachments and uploads — the HTTP client for the static file service (SFS): put, get, and delete a file by key over … |
| [`stripe_sdk_types`](stripe_sdk_types/AGENTS.md) | Billing: binds `stripe_provider::StripeTypes` to the `async-stripe` SDK's own ids and status (`StripeSdk`). |
| [`sync_service_client`](sync_service_client/AGENTS.md) | Part of the Documents (collaborative editing/sync) feature — the HTTP client for the deployed sync service (`services/sync_service`, a Cloudflare Durable Object) … |
| [`turso-opfs`](turso_opfs/AGENTS.md) | A browser-only Turso `Clock`/`IO`/`File` adapter over a worker's Origin Private File System. |

## Recipes

- Add a crate here: create `crates/clients/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
