# crates/clients/services

Clients for Macro's own services: typed HTTP clients other crates use to call a
deployed Macro service (`*_service_client`, `connection_gateway_client`,
`lexical_client`, `computer_wake_client`, `connect_client`), the
authentication service's and the agent harness's internal gRPC APIs
(`authentication_service_rpc`, `agent_harness_rpc`), the Firecracker
host agent's REST contract (`firecracker_host_api`), and the Redis-backed
`macro_cache_client` and `macro_sha_count_client`.

Each crate holds no domain logic; a service's URL comes from
`crates/platform/config/service_urls` (see `.agents/rules/config-and-service-urls.md`).
Group notes and the crate table: [`../README.md`](../README.md).
