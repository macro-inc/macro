# crates/clients

## What it is

Outbound HTTP and SDK clients, in two subgroups: `services/` holds clients for
Macro's own services (`*_service_client`, the Firecracker host API, and
the connect, gateway, lexical, cache and SHA-count clients); `vendors/` holds vendor
SDK clients (Anthropic, FusionAuth, Gmail, Loops, OpenBao, OpenSearch, Stripe,
analytics) and the Redis wrapper. A client crate holds no domain logic; domain
crates implement their ports over it. Layer: `clients`. The on-device GraphQL
cache is `crates/local_cache`.

The layer is in [`.config/layers.toml`](../../.config/layers.toml), which
lists what it may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`services/agent_harness_rpc`](services/agent_harness_rpc/AGENTS.md) | Part of AI sessions: the internal replica-to-replica command-forwarding gRPC contract, mTLS client, and SPIFFE caller policy for `services/agent_harness_service`. |
| [`services/authentication_service_rpc`](services/authentication_service_rpc/AGENTS.md) | Part of shared infrastructure: the internal gRPC contract, mTLS client, and authorization policy for `services/authentication_service` (provider tokens, account links, AI billing, and team agent operations). |
| [`services/connection_gateway_client`](services/connection_gateway_client/) | Part of shared infrastructure: the HTTP client for `services/connection_gateway_service`, pushing best-effort realtime messages (invalidation events, channel messages … |
| [`services/document_storage_rpc`](services/document_storage_rpc/AGENTS.md) | Part of shared infrastructure: the internal gRPC contract, mTLS client, and SPIFFE caller policy for `services/document_storage_service` (cleanup lifecycle and internal search). |
| [`services/document_storage_service_client`](services/document_storage_service_client/AGENTS.md) | Shared infrastructure for the Documents feature (and the other entities DSS hosts): a Rust HTTP client for `document_storage_service` (DSS) covering documents, projects … |
| [`services/email_service_rpc`](services/email_service_rpc/AGENTS.md) | Part of the Email feature: the internal gRPC contract, mTLS client, and SPIFFE caller policy for `services/email_service` (recent mail, agent mailboxes, mail admin, and ahead reply drafts). |
| [`services/firecracker_host_api`](services/firecracker_host_api/AGENTS.md) | The REST contract of the Firecracker host agent (`services/firecracker_host_service`) for Macro computers: the requests `hosted_runtimes`' `FirecrackerFleet` sends over mTLS … |
| [`services/lexical_client`](services/lexical_client/AGENTS.md) | Belongs to Documents: the Rust-side HTTP client for `lexical_service`, plus a parser for Lexical's markdown subset, used by any backend crate that needs to read or … |
| [`services/macro_cache_client`](services/macro_cache_client/AGENTS.md) | Belongs to shared infrastructure (authentication): Redis-backed rate limiters for auth-adjacent flows, one module per limited action, each gated behind its own Cargo … |
| [`services/macro_sha_count_client`](services/macro_sha_count_client/AGENTS.md) | Part of document/file storage. |
| [`services/search_processing_rpc`](services/search_processing_rpc/AGENTS.md) | Part of the Search feature: the internal gRPC contract, mTLS client, and SPIFFE caller policy for `services/search_processing_service` (scoped channel backfills and job status). |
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
