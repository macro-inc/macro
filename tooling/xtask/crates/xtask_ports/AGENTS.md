# xtask_ports

Host ports and Docker subnets for local stacks, so any number of named
instances share one machine without a `--port-base`. `xtask_local` reads Docker
and calls this crate, which never talks to Docker, so every decision is
testable from plain data.

A start takes `Registry::lock()` (a flock on the `instances.lock` file in the
`macro-local` state directory), reads a `Machine` snapshot, and
`Locked::allocate` picks a window (its containers', then its last record, then
the hashed one, then the next free) and a `10.254.<n>.0/24` clear of live
networks and host routes, recording both with the owner's pid. The same call
after the build is the recheck; teardown calls `Locked::release`.

## Checks

- `cargo test -p xtask_ports`
- `cargo test -p xtask_local --features local-stack`

## Gotchas

- Append new `Port` variants: offsets are declaration order, and inserting one
  moves every running named instance's later ports.
- `Port::Imap` reserves the internal IMAP engine API without exposing it through the browser proxy.
- Changing `fnv1a`, `WINDOW_START`, `STRIDE` or the block layout moves existing
  instances; `layout/test.rs` pins the values.
- Registry tests run the test binary again as child processes
  (`registry::test::child_process`); a new child role goes there.
- Collision tests hold their own listeners on ports the OS picks; never assume
  a fixed port is free.
- `probe::bindable` binds `0.0.0.0`; on macOS that succeeds beside a server
  bound to loopback, so use `probe::accepting` to find a squatter.

Port windows and subnets:
[running locally](../../../../docs/development/running-locally.md);
[new service guide](../../../../docs/guides/new-service.md) step 6.
