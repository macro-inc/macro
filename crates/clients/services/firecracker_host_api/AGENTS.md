# firecracker_host_api

The contract of the Firecracker host agent (`services/firecracker_host_service`) for
Macro computers: what `hosted_runtimes`' `FirecrackerFleet` sends over mTLS, the answers,
the exec frames of the guest's vsock link, host-to-host moves, and the MMDS document guests
read. `crates/clients/services/firecracker_host_rpc` carries these types over gRPC (the
agent's only API); fleet policy → `crates/ai/teammates/hosted_runtimes`; the guest → `nix/macro-box`.

## Checks

- `cargo test -p firecracker_host_api`
- `cargo test -p firecracker_host_rpc` round-trips every type through the proto
  (`convert/test.rs`): a field change must keep it green.

## Gotchas

- `mmds.rs` keys are snake_case (the guest's contract) and must match
  `nix/macro-box/files/macro-restore` and
  `hosted_runtimes_core::enrollment::MMDS_ENROLLMENT_PATH`.
- A golden fixes vCPUs and memory, so goldens are keyed by image and shape (`GoldenKey`).
- Moves between hosts use an agent-to-agent peer protocol: a JSON line, then a raw
  `zfs send` stream over the WireGuard mesh (`src/moves.rs`).
