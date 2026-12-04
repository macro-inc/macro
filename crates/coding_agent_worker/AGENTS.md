# coding_agent_worker

## What it is

Part of agent sessions: `macrod`, the harness daemon operators run on their own
machine or a Macro computer. It serves a registered harness's agent sessions,
bridges the local ACP process (Claude Code, Codex, ...), drives native herdr
sessions, and shows it all in one terminal control panel.

## Start here

- `src/main.rs`: CLI entrypoint and composition root.
- `src/config.rs`: `macrod.toml`, machine-local only (`config.example.toml`);
  `src/profiles.rs` picks which config a process serves.
- `src/daemon.rs` + `src/runtime.rs`: harness connection, ACP bridge, trigger
  stream and reconnects; `src/trigger.rs` + `src/dispatch.rs` turn trigger
  events into session calls.
- `src/enroll.rs`, `src/computer.rs`, `src/agent_env.rs`: Macro computer
  enrollment and per-session hooks.
- `src/herdr.rs` + `README.md`: native herdr sessions; the README is their
  behavior contract.
- `src/update.rs`, `src/handoff.rs`: self-update and the Unix hot handoff.

## Scope

- Owns: the `macrod` binary: config, pairing, bridge, trigger dispatch, herdr
  control, self-update and the TUI.
- Not here: trigger vocabulary → `crates/agent_trigger`; provider transcript
  folding → `crates/folds/`; the harness service →
  `services/agent_harness_service`.

## Recipes

- Add a config field: `src/config.rs` → `config.example.toml` →
  `default.macrod.toml` → `src/tui/config_form/`.
- Handle a new trigger kind: `src/trigger.rs` → `src/dispatch.rs` → tests.
- Add a herdr control: `src/herdr/controls/` → `README.md` → `src/herdr/acp_agent/`.

## Checks

- `timeout 30m cargo nextest run -p coding_agent_worker` (not plain `cargo test`:
  it can hang for hours).
- `just run` here serves `<repo root>/macrod.toml`, not `~/.macrod/macrod.toml`.
- Self-update: `e2e/build_releases.sh`, `e2e/update_e2e.py`,
  `e2e/installer_test.sh` (usage in each script).
- Release build: `OPENSSL_NO_VENDOR=0 just build-static` (Nix devshell); after
  panel, relay or allocator changes run `python3 e2e/memory_soak.py --binary`
  on that musl binary.
- `cargo tree -p coding_agent_worker -i rdkafka-sys --target
  x86_64-unknown-linux-musl` must find nothing (breaks static/Windows builds).

## Gotchas

- `macrod.toml` holds only machine-local settings. Name, ownership and
  permission bypass live on the web harness row; never put a launch command there.
- Channel and document triggers carry the source message id as
  `ControlRequest.action_id` through retries; external chat replies depend on it.
- Paired credentials stay scope-free; resolve webhook scope from current
  `shared_team_ids`.
- Enrollment writes only the config, credential and markers (`/etc` is
  read-only on the guest), and never carries agent credentials: they arrive
  over the socket (`ApplyAgent`) and are staged by `src/agent_env.rs`.
- Bump `FORMAT_VERSION` in `src/handoff.rs` when `HandoffState` changes.
- Updates wait for idle (the service ends a turn when the connection closes).
  Only tagged release builds update; `macrod service` never does.
- The Codex bridge never picks a sandbox mode for a session, least of all full
  access (`src/codex_policy.rs`).
- `src/herdr/` is `#[cfg(unix)]`. Every herdr call goes through `HerdrCli`; add
  capabilities to both backends in `src/herdr/cli/` (`legacy.rs`, `hc.rs`), and
  find `hc` via `HC_BIN`, never `PATH`.
- Spawn bare commands through `launchable` (`src/executable.rs`) so Windows
  `.cmd` shims resolve; the ACP child is killed with its whole process tree.
- The musl build uses mimalloc: zig's libc malloc grew resident memory by
  gigabytes. The panel uses the system DNS resolver so VPN changes apply.
- `STREAM_START_TIMEOUT` (`src/outbound/stream.rs`) must stay above the
  service's keep-alive interval.
- Every TUI frame passes `ColorSupport::fit_buffer`; new draw calls must too.
  In service mode stdout is the daemon protocol.
- Windows builds run in the `build_agent_daemon_on_tag` workflow; dispatch it
  only with approval.

## Related

- `README.md` · `docs/architecture/macro-computers.md`
