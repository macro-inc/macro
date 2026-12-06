# crates/clients

Outbound HTTP and SDK clients, in two subgroups: `services/` holds clients for
Macro's own services (`*_service_client`, the Firecracker host API and its gRPC service, the wake,
connect, gateway, lexical, cache and SHA-count clients); `vendors/` holds vendor
SDK clients (Anthropic, FusionAuth, Gmail, Loops, OpenBao, OpenSearch, Stripe,
analytics) and the Redis wrapper. A client crate holds no domain logic; domain
crates implement their ports over it. Layer: `clients`. The on-device GraphQL
cache is `crates/local_cache`.

Crates: [`services/authentication_service_client`](services/authentication_service_client/), [`services/computer_wake_client`](services/computer_wake_client/AGENTS.md), [`services/connect_client`](services/connect_client/AGENTS.md), [`services/connection_gateway_client`](services/connection_gateway_client/), [`services/document_storage_service_client`](services/document_storage_service_client/AGENTS.md), [`services/email_service_client`](services/email_service_client/AGENTS.md), [`services/firecracker_host_api`](services/firecracker_host_api/AGENTS.md), [`services/firecracker_host_rpc`](services/firecracker_host_rpc/AGENTS.md), [`services/lexical_client`](services/lexical_client/AGENTS.md), [`services/macro_cache_client`](services/macro_cache_client/AGENTS.md), [`services/macro_sha_count_client`](services/macro_sha_count_client/AGENTS.md), [`services/search_service_client`](services/search_service_client/), [`services/static_file_service_client`](services/static_file_service_client/AGENTS.md), [`services/sync_service_client`](services/sync_service_client/AGENTS.md), [`vendors/analytics_client`](vendors/analytics_client/AGENTS.md), [`vendors/anthropic`](vendors/anthropic/AGENTS.md), [`vendors/fusionauth`](vendors/fusionauth/AGENTS.md), [`vendors/gmail_client`](vendors/gmail_client/AGENTS.md), [`vendors/loops_client`](vendors/loops_client/AGENTS.md), [`vendors/macro_redis`](vendors/macro_redis/AGENTS.md), [`vendors/openbao_client`](vendors/openbao_client/AGENTS.md), [`vendors/opensearch_client`](vendors/opensearch_client/AGENTS.md), [`vendors/opensearch_query_builder`](vendors/opensearch_query_builder/), [`vendors/stripe_sdk_types`](vendors/stripe_sdk_types/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
