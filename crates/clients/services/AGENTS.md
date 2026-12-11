# crates/clients/services

Clients for Macro's own services: typed gRPC (`*_rpc`) and HTTP clients other
crates use to call a deployed Macro service (`agent_harness_rpc`,
`authentication_service_rpc`, `document_storage_rpc`, `email_service_rpc`,
`search_processing_rpc`, `*_service_client`, `connection_gateway_client`,
`lexical_client`), the Firecracker host agent's REST contract
(`firecracker_host_api`), and the Redis-backed `macro_cache_client` and
`macro_sha_count_client`.

Each crate holds no domain logic; a service's URL comes from
`crates/platform/config/service_urls` (see `.agents/rules/config-and-service-urls.md`).
Group notes and the crate table: [`../README.md`](../README.md).
