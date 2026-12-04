# firecracker_host_api

## What it is

The contract of the Firecracker host agent (`services/firecracker_host_service`)
for Macro computers: the requests `hosted_runtimes`' `FirecrackerFleet` sends
over mTLS, the answers, the exec protocol, and the MMDS document guests read.
`crates/firecracker_host_rpc` carries these types over gRPC.

## Start here

- `src/lib.rs`: power states and idempotency. The calls are the RPCs of
  `crates/firecracker_host_rpc/proto/firecracker_host/v1/host.proto`.
- `src/computer.rs`: create, enrollment, and `Computer`.
- `src/exec.rs`: exec frames on the vsock link to
  `services/firecracker_guest_agent_service`; the gRPC `Exec` stream carries
  the same messages.
- `src/mmds.rs`: the guest's MMDS document (snake_case: the guest's contract).
- `src/moves.rs`: moving a computer between hosts: the control plane's
  requests and the agent-to-agent peer protocol (JSON line + raw `zfs send`
  stream over the WireGuard mesh).

## Scope

- Owns: wire types and error codes. The gRPC mapping (proto, status codes)
  is `firecracker_host_rpc`'s.
- Not here: the agent (`services/firecracker_host_service`), fleet policy
  (`crates/hosted_runtimes`), the guest side (`nix/macro-box`).

## Gotchas

- `mmds.rs` keys must match `nix/macro-box/files/macro-restore` and
  `hosted_runtimes::domain::enrollment::MMDS_ENROLLMENT_PATH`.
- A golden fixes vCPUs and memory, so goldens are keyed by image and shape
  (`GoldenKey`).

## Boundaries

- Used by: `firecracker_host` (the agent), `firecracker_host_rpc` (the same
  contract over gRPC, in these types), `hosted_runtimes` (`FirecrackerFleet`,
  through `firecracker_host_rpc`), `firecracker_guest_agent` (exec frames),
  `coding_agent_worker` (MMDS).

## Checks

- `cargo test -p firecracker_host_api`
- `cargo test -p firecracker_host_rpc` round-trips every type through the
  proto (`convert/test.rs`): a field change keeps it green.
