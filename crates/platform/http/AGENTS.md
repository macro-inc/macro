# crates/platform/http

HTTP plumbing: Axum helpers and middleware (`macro_axum_utils`,
`macro_middleware`, `macro_tower_layers`, `macro_cors`), client IP extraction,
the shared upstream error type, the egress guard, pinned TLS, typed RPC services (`macro_rpc`, and `macro_rpc_build` for their build scripts), and rate limiting.

Crates: [`egress_guard`](egress_guard/AGENTS.md), [`ip_extractor`](ip_extractor/AGENTS.md), [`macro_axum_utils`](macro_axum_utils/AGENTS.md), [`macro_cors`](macro_cors/AGENTS.md), [`macro_middleware`](macro_middleware/AGENTS.md), [`macro_rpc`](macro_rpc/AGENTS.md), [`macro_rpc_build`](macro_rpc_build/AGENTS.md), [`macro_tower_layers`](macro_tower_layers/AGENTS.md), [`pinned_tls`](pinned_tls/AGENTS.md), [`rate_limit`](rate_limit/AGENTS.md), [`upstream_error`](upstream_error/AGENTS.md).

Group notes and the full crate table: [`../README.md`](../README.md).
