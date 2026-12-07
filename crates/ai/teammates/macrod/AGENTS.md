# macrod

`macrod`, the harness daemon on an operator's machine or a Macro computer: it
serves a registered harness's agent sessions, bridges the local ACP process,
drives native herdr sessions (`README.md` is their behavior contract) and
shows them in a terminal panel. See `docs/architecture/macro-computers.md`.

## Checks

- `cargo nextest run -p macrod` (~20 s; nextest kills a test
  stuck past two minutes). Plain `cargo test` has no such limit.
- `just run` here serves `<repo root>/macrod.toml`, not `~/.macrod/macrod.toml`.
- Release: `just build-static` (Nix devshell); after panel,
  relay or allocator changes run `e2e/memory_soak.py --binary` on it.
- `cargo tree -p macrod -i rdkafka-sys --target
  x86_64-unknown-linux-musl` must find nothing (breaks static/Windows builds);
  so must `-i openssl-sys` (the musl build has no OpenSSL to link).

## Gotchas

- `macrod.toml` is machine-local only; name, ownership and permission bypass
  live on the web harness row. Never put a launch command there.
- Channel and document triggers carry the source message id as
  `ControlRequest.action_id` through retries; external chat replies need it.
- Paired credentials stay scope-free; resolve webhook scope from current
  `shared_team_ids`.
- Enrollment writes only config, credential, `telemetry.env` and the marker
  (`/etc` is read-only on the guest). macrod runs only on a person's
  computer; an agent's runs the teammate guest daemon (`teammates_admin
  guest`) instead, so nothing here handles agents.
- Bump `FORMAT_VERSION` in `src/handoff.rs` when `HandoffState` changes.
- Updates wait for idle; only tagged release builds update, never `macrod
  service`.
- The Codex bridge never picks a sandbox mode, least of all full access.
- An agent that lists models only in the legacy `models` catalog gets a `model`
  select from the bridge (`src/legacy_models.rs`), set with `session/set_model`.
- `src/herdr/` is `#[cfg(unix)]`. Every herdr call goes through `HerdrCli`;
  add capabilities to both backends in `src/herdr/cli/` and find `hc` via
  `HC_BIN`, never `PATH`.
- Spawn bare commands through `launchable` so Windows `.cmd` shims resolve; the
  ACP child is killed with its whole process tree.
- The musl build uses mimalloc (zig's libc malloc grew memory by gigabytes);
  the panel uses the system DNS resolver so VPN changes apply.
- `STREAM_START_TIMEOUT` stays above the service's keep-alive interval.
- Every TUI frame passes `ColorSupport::fit_buffer`; in service mode stdout is
  the daemon protocol.
- Windows builds run in `build_agent_daemon_on_tag`; dispatch only with
  approval.
