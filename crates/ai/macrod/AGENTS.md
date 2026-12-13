# macrod

`macrod`, the harness daemon on an operator's machine or a Macro computer:
serves a registered harness's agent sessions, bridges local ACP processes,
drives native herdr sessions (`README.md` is their contract) and shows them in
a terminal panel. See `docs/architecture/macro-computers.md`.

## Checks

- `cargo nextest run -p macrod_core -p macrod_cli` (~20 s; kills tests past 2m).
- `just run` here serves `<repo root>/macrod.toml`, not `~/.macrod/macrod.toml`.
- Release: `just build-static` (Nix devshell); after panel, relay or allocator
  changes run `e2e/memory_soak.py --binary` on it.
- `cargo tree -p macrod_cli -e normal -i rdkafka-sys --target
  x86_64-unknown-linux-musl` and `-i openssl-sys` must both be empty.

## Gotchas

- Hexagonal split: `core/` (`macrod_core`) is pure zero-I/O newtypes,
  `HarnessAdapter`, `MuxRouter`, and transcript framing; `cli/` (`macrod_cli`,
  bin `macrod`, no `lib.rs`) hosts async I/O, TUI, and Herdr/FS adapters. Keep
  all harness-specific branching in `macrod_core::adapter`.
- `macrod.toml` is machine-local only; name, ownership and permission bypass
  live on the web harness row (never put a launch command here). `[harness]` is
  optional (omitting it runs remote-control-only mode for adopted sessions).
- Channel/document triggers carry source message id as
  `ControlRequest.action_id` through retries; external chat replies need it.
- Paired credentials stay scope-free; resolve webhook scope from
  `shared_team_ids`.
- Enrollment writes only config, credential, `telemetry.env` and marker
  (`/etc` is read-only on guest). macrod runs only on a person's computer
  (agents run `teammates_admin guest`).
- Bump `FORMAT_VERSION` in `cli/src/handoff.rs` when `HandoffState` changes.
- Updates wait for idle; only tagged release builds update, never `macrod service`.
- Codex never gets a sandbox mode; `cli/src/guard.rs` vets every Macro frame.
- `cli/src/herdr/` is `#[cfg(unix)]`. Route herdr calls through `HerdrCli`,
  add capabilities to both backends in `cli/src/herdr/cli/`, and find `hc` via
  `HC_BIN`, never `PATH`.
- `AcpMux` (`cli/src/acp_mux.rs` + `macrod_core::mux`) routes `adopted:<uuid>`
  sessions; `NativeSessionId`/`AdoptedSessionId` reject traversal by type.
- `macrod mcp` (`cli/src/mcp_server/` + `macrod_core::mcp`) speaks MCP over
  stdio to owner-only local IPC (`~/.macrod/run/<profile>.sock`, `0700`/`0600`
  + peer UID; owner-only Named Pipe on Windows); `[mcp] auto_start` defaults on.
- Spawn bare commands through `launchable` for Windows `.cmd` shims; kill the
  ACP child with its process tree.
- Musl uses mimalloc (zig libc malloc grew by GBs); panel uses system DNS so
  VPN changes apply. `STREAM_START_TIMEOUT` stays above keep-alive interval.
- Every TUI frame passes `ColorSupport::fit_buffer`; in service mode stdout is
  the daemon protocol. Windows builds run in `build_agent_daemon_on_tag`
  (dispatch only with approval).
