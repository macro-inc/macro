# local_telemetry_config

The local telemetry settings file, off switch and Doppler provisioning, shared
by `xtask_local_telemetry` (which buffers and sends) and `tooling/mj`. Behaviour
and gotchas: [xtask_local_telemetry](../xtask/crates/xtask_local_telemetry/AGENTS.md).

## Gotchas

- The crate is outside workspace-hack (`.config/hakari.toml`): mj builds it as
  a `path` dependency from its own workspace and lockfile, where the hack crate
  doesn't resolve. Its `workspace = true` versions come from the root
  `Cargo.toml`, which mj's Nix source therefore includes.
- No HTTP client or async runtime here: mj must stay small. Sending belongs to
  the caller.
