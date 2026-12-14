# firecracker_host_api

The REST contract of the Firecracker host agent (`services/firecracker_host_service`) for
Macro computers: what `hosted_runtimes`' `FirecrackerFleet` sends over mTLS, the answers,
the exec protocol (shared by the control-plane WebSocket and the guest's vsock link),
host-to-host moves, and the MMDS document guests read. Routes and HTTP statuses are the
agent's; fleet policy → `crates/ai/teammates/hosted_runtimes`; the guest → `nix/macro-box`.

## Checks

- `just rust-test -p firecracker_host_api`
- `just rust-test -p firecracker_host` runs the client against the real router
  (`the_client_and_the_router_agree_on_every_route`): a route or body change must keep it
  green.

## Gotchas

- `HostClient` (feature `client`) is the one client: a `firecracker_host.request` span per
  call, pinned mTLS; `test-support` adds `HostClient::over_plain_http`.
- `mmds.rs` keys are snake_case (the guest's contract) and must match
  `nix/macro-box/files/macro-restore` and
  `hosted_runtimes_core::enrollment::MMDS_ENROLLMENT_PATH`.
- A golden fixes vCPUs and memory, so goldens are keyed by image and shape (`GoldenKey`).
- Moves between hosts use an agent-to-agent peer protocol: a JSON line, then a raw
  `zfs send` stream over the WireGuard mesh (`src/moves.rs`).
