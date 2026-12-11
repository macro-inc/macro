# Typed RPC services

A service built on `crates/platform/http/macro_rpc` is two layers. Its proto and the tonic +
prost code generated from it stay private to the service's crate. Over them a
hand-written SDK speaks only domain types: a service trait, an adapter from the
generated server trait to it, and a client implementing the same trait. Callers
and service code see only the trait. The first service on it is the
Firecracker host agent's (`firecracker_host_rpc`, #12888).

## Add a service

1. `proto/<package>/v1/*.proto`, in a package whose first segment is not a Rust
   keyword (`macro.` is). Root `buf.yaml` configures `buf build`, `buf format`,
   and `buf lint` (`STANDARD` rules tuned for Macro's service and shared
   request/response naming); run `just proto-check` (or `just check`) to
   validate and `just proto-fmt` to format. PR CI enforces the same checks in
   `Proto / Proto format, lint & schema` using the `proto-lint` Nix dev shell.
2. `build.rs` is `macro_rpc_build::build()` (a build-dependency on
   `macro_rpc_build`): it compiles every proto under `proto/` with `protox`
   (no `protoc`), generates the tonic + prost code and `<package>.macro_rpc.rs`
   typed wrappers, and writes the descriptor set for reflection. The generated
   module stays private:
   ```rust
   mod generated {
       macro_rpc::include_proto!("my_service.v1");
   }
   ```
   `macro_rpc::include_proto!` pulls in the tonic + prost types,
   `FILE_DESCRIPTOR_SET`, and the generated `macro_rpc` wrappers:
   - `methods::<service>::<METHOD>`: compile-time `macro_rpc::client::Method`
     constants (no hand-typed method strings).
   - `Rpc` (package-wide) and `<Service>Rpc` (per-service): exhaustive method
     enums implementing `macro_rpc::server::RpcMethod` with `ALL` slices.
   - `<Service>RpcClient`: typed client stub over `TracedChannel` that applies
     `COMPRESSION` and message-size limits in `new(channel, max_message_bytes)`
     and exposes typed unary and bidirectional streaming methods.
   - `Authorized<Service><Inner, Policy>`: tonic server wrapper that enforces a
     `CallerPolicy<Rpc>` before every RPC and applies `COMPRESSION` and
     message-size limits in `into_server(max_message_bytes)`.
3. `convert.rs`: `From` domain → proto, `TryFrom` proto → domain with
   `macro_rpc::convert` (`required!(message.field)`, `required_into!`,
   `narrow!`, `date_time!`, which label a failure with the field's name);
   a round trip and a refusal per message.
4. An `ErrorCodes` impl for the domain's error code, which derives strum's
   `Display`, `IntoStaticStr` and `EnumString` in `SCREAMING_SNAKE_CASE`: its
   string form is the `ErrorInfo` reason, so there is no reason table.
5. Caller policy (`caller.rs`): define the service's `Caller` enum (deriving
   `strum::EnumString` and `strum::IntoStaticStr` in `kebab-case`) and an
   exhaustive `match` over the generated `Rpc` enum wrapped in
   `macro_rpc::server::SpiffePolicy::new(...)`. Adding an RPC to `.proto` fails
   compilation until its caller allowlist is updated; missing, unknown, or
   disallowed peers are rejected with a bare `PERMISSION_DENIED` (no domain
   `ErrorInfo`) before the inner handler runs. Pinned-cert services (such as
   Firecracker host agents) opt in explicitly with
   `PinnedPeerPolicy::trust_pinned_mtls_client()`.
6. The service trait in domain types; the server adapter (`error_status`,
   `invalid_argument`, `caller_deadline` + `bounded` for streams, `Draining` +
   `end_on_drain` for a stream as long as its caller wants) wrapped in
   `Authorized<Service>::new(adapter, policy).into_server(MAX_MESSAGE_BYTES)`
   and registered with `ServerBuilder::add_service` plus
   `generated::FILE_DESCRIPTOR_SET`; the client implementing the trait through
   `<Service>RpcClient`, marking only idempotent calls `Idempotent`.
7. In-process tests: `RpcServer::serve_connection` over `tokio::io::duplex`;
   a per-method policy test serves the connection as a given caller with
   `serve_connection_from(io, Some(PeerIdentity::new(...)), ...)`. Tests that watch spans across the wire need a binary of their own (`tests/`):
   tracing caches callsite interest process-wide.

## Transport security

Every connection is mTLS (`client::Credentials`). Firecracker hosts pin
self-signed certificates (`Pinned`). Services inside Macro's network hold
leaves of their environment's private CA (`CaSigned`, `macro_rpc::tls`): the
leaf's URI SAN is the service's identity (`spiffe://macro.com/<env>/<service>`),
the client checks the server's, and the server hands each request the
caller's as a `PeerIdentity` for the service's own per-method policy. Report
the leaf's expiry at startup (`report_certificate_expiry`) and keep the value
it returns for the service's life: dropping it stops the expiry gauge. Behind
a layer-4 load balancer, set `max_connection_age` so connections re-spread.
An aged connection is dropped `max_connection_age_grace` (30 s by default)
after its GOAWAY, streams in flight included, and `bidirectional` does not
reopen a stream: a service with long-lived streams sets the grace to cover
them, or its client reopens (and resumes) a stream the drop ends. Server
shutdown uses the same grace to bound how long a connection can stay open,
including when a client stops reading responses.

## Deploy an internal service

Add the service identity and its Doppler project to
`infra/stacks/internal-pki/doppler-projects.ts` (see the
[internal PKI stack](../../infra/stacks/internal-pki/README.md)), declare the
same `(identity, doppler_project, binaries)` entry under `internal_rpc` in
`.github/services-config.json`, and add the service to the local issuer in
`xtask_local::local::internal_rpc`. Every internal RPC service and caller
unconditionally requires `INTERNAL_RPC_CERTIFICATE`, `INTERNAL_RPC_PRIVATE_KEY`,
and `INTERNAL_RPC_CA_BUNDLE` at startup (no optional fallback or legacy
plaintext/HTTP path): load them with `macro_rpc::tls::InternalRpcCredentials::load`
in the composition root under `services/**` and inject credentials or clients
into library crates under `crates/**` (enforced by ast-grep).

`Cloud Storage / check` runs `cargo x doppler-bins --check-rpc-ownership`
offline (without `DOPPLER_TOKEN`, including on fork PRs) on every Rust PR to
verify inventory integrity and confirm that every active deployed binary
referencing `InternalRpcCredentials` or transitively depending (through
resolved normal features) on an internal `*_rpc` crate is declared under
`internal_rpc`. `Infra / check` runs `infra/stacks/internal-pki/certificates.test.ts`
on changes to either `infra/**` or `.github/services-config.json` to enforce
exact parity with `doppler-projects.ts`.

The Doppler CI job (`Cloud Storage / doppler-config`) re-runs those ownership
checks and validates live `dev` and `prd` Doppler leaves for every active
`internal_rpc` owner whose declared binaries actually use internal RPC
(transitively depending on an internal `*_rpc` crate or referencing
`InternalRpcCredentials` in non-test code) whenever `check_all` triggers or a
change touches one of those binaries or its transitive normal workspace
dependency closure. Pre-declared identities whose binaries do not yet use
internal RPC are skipped until their first `*_rpc` dependency or credential
load lands, so `internal-pki` entries can merge before `pulumi up`. For
multi-service tests, enable `macro_rpc`'s `test-support` feature and issue each
service a leaf from one `InternalRpcAuthority` per scenario.

Serve through `InternalRpcLoadBalancer` on a dedicated port and allow ingress
from the caller task security groups. Internal services switch directly to
typed gRPC with `INTERNAL_RPC_*` credentials required unconditionally.

Replica-to-replica services that dial a specific peer task by its advertised
private VPC IP (such as `agent-harness-service` on TCP `:8449` via
`agent_harness_rpc` and `harness_replica.address`) use a self-to-self security
group ingress rule on `:8449` and container port mapping instead of an NLB
target group, verifying the peer's SPIFFE URI SAN
(`spiffe://macro.com/<env>/agent-harness-service`) over mTLS.

## Add an RPC

The proto → `convert.rs` (+ a round trip and a refusal in its tests) → the
exhaustive `Rpc` allowlist in `caller.rs` → the service trait → the server
adapter → the client (via `<Service>RpcClient`) → the service's implementation
→ an over-the-wire test through the client.
