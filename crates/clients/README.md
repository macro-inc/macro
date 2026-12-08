# crates/clients

## What it is

Outbound HTTP and SDK clients, in two subgroups: `services/` holds clients for
Macro's own services (`*_service_client`, the Firecracker host API, the wake,
connect, gateway, lexical, cache and SHA-count clients); `vendors/` holds vendor
SDK clients (Anthropic, FusionAuth, Gmail, Loops, OpenBao, OpenSearch, Stripe,
analytics) and the Redis wrapper. A client crate holds no domain logic; domain
crates implement their ports over it. Layer: `clients`. The on-device GraphQL
cache is `crates/local_cache`.

The layer is in [`.config/layers.toml`](../../.config/layers.toml), which
lists what it may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`services/authentication_service_client`](services/authentication_service_client/) | Part of shared infrastructure: the typed Rust client other services use to call `authentication_service`'s internal API (users, Google access tokens, AI billing hooks … |
| [`services/computer_wake_client`](services/computer_wake_client/AGENTS.md) | Part of agent teammates: the client a service uses to wake the Macro computer that runs an agent teammate, and the wake route's wire types. |
| [`services/connect_client`](services/connect_client/AGENTS.md) | A pinned copy of Macro Connect's public Rust client, [upstream source](https://github.com/macro-inc/macro-connect/tree/0814a613fe2d62c2aea6ce34863f7d14830c12df/crates/connect_client) in the private repo macro-inc/macro-connect, at commit `0814a61`. |
| [`services/connection_gateway_client`](services/connection_gateway_client/) | Part of shared infrastructure: the HTTP client for `services/connection_gateway_service`, pushing best-effort realtime messages (invalidation events, channel messages … |
| [`services/document_storage_service_client`](services/document_storage_service_client/AGENTS.md) | Shared infrastructure for the Documents feature (and the other entities DSS hosts): a Rust HTTP client for `document_storage_service` (DSS) covering documents, projects … |
| [`services/email_service_client`](services/email_service_client/AGENTS.md) | Part of the Email feature: a Rust HTTP client for `email_service` — message/thread lookups by id, thread owner lookup, a user's newest inbox messages read live from the … |
| [`services/email_service_rpc`](services/email_service_rpc/AGENTS.md) | The email service's internal API as a gRPC service on `macro_rpc`: recent mail, agent mailboxes, the `mail` command and drafts ahead (proto, traits, server adapter, `EmailRpcClient`, caller policy). |
| [`services/firecracker_host_api`](services/firecracker_host_api/AGENTS.md) | The REST contract of the Firecracker host agent (`services/firecracker_host_service`) for Macro computers: the requests `hosted_runtimes`' `FirecrackerFleet` sends over mTLS … |
| [`services/lexical_client`](services/lexical_client/AGENTS.md) | Belongs to Documents: the Rust-side HTTP client for `lexical_service`, plus a parser for Lexical's markdown subset, used by any backend crate that needs to read or … |
| [`services/macro_cache_client`](services/macro_cache_client/AGENTS.md) | Belongs to shared infrastructure (authentication): Redis-backed rate limiters for auth-adjacent flows, one module per limited action, each gated behind its own Cargo … |
| [`services/macro_sha_count_client`](services/macro_sha_count_client/AGENTS.md) | Part of document/file storage. |
| [`services/search_service_client`](services/search_service_client/) | Part of the Search feature. |
| [`services/static_file_service_client`](services/static_file_service_client/AGENTS.md) | Shared infrastructure for attachments and uploads — the HTTP client for the static file service (SFS): put, get, and delete a file by key over … |
| [`services/sync_service_client`](services/sync_service_client/AGENTS.md) | Part of the Documents (collaborative editing/sync) feature — the HTTP client for the deployed sync service (`services/sync_service`, a Cloudflare Durable Object) … |
| [`vendors/analytics_client`](vendors/analytics_client/AGENTS.md) |  |
| [`vendors/anthropic`](vendors/anthropic/AGENTS.md) | Part of AI: the SDK client for the Anthropic Messages API that the rest of the product's AI surfaces (via `agent`) build requests against, plus an OpenAI-compatible … |
| [`vendors/fusionauth`](vendors/fusionauth/AGENTS.md) | Backs the Authentication feature: a FusionAuth API client for OAuth/identity-provider login, user management, JWTs, and passwordless/password flows against the … |
| [`vendors/gmail_client`](vendors/gmail_client/AGENTS.md) | Backs the Email feature's Gmail sync: a thin Gmail API client, `GmailClient`, wrapping per-area modules (messages, threads, labels, filters, history, contacts, watch) … |
| [`vendors/loops_client`](vendors/loops_client/AGENTS.md) |  |
| [`vendors/macro_redis`](vendors/macro_redis/AGENTS.md) |  |
| [`vendors/openbao_client`](vendors/openbao_client/AGENTS.md) | Typed OpenBao 2.7.2 client for the Passwords provider. |
| [`vendors/opensearch_client`](vendors/opensearch_client/AGENTS.md) | Part of the Search feature. |
| [`vendors/opensearch_query_builder`](vendors/opensearch_query_builder/) | Part of the Search feature. |
| [`vendors/stripe_sdk_types`](vendors/stripe_sdk_types/AGENTS.md) | Billing: binds `stripe_provider::StripeTypes` to the `async-stripe` SDK's own ids and status (`StripeSdk`). |

## Recipes

- Add a crate here: create `crates/clients/services/<name>` (a Macro service)
  or `crates/clients/vendors/<name>` (a vendor SDK) with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
