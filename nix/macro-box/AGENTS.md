# nix/macro-box

Macro computer guest: NixOS module (`_guest.nix`, `macro.box.*`) for Firecracker
snapshot microVMs (`_firecracker*.nix`, `files/macro-restore`) and dev DockerFleet.
Docs: `docs/architecture/firecracker-computers.md`,
`docs/runbooks/firecracker-computers-rollout.md`.

## Image runtime pin

- `image-runtime.json` pins a released runtime (`sourceSha`, `version` required,
  `digest`, `drvPath`; boot unreleased via `macro.box.agent.runtime`) and ships
  `identity` (`<sourceSha>:<digest>`) so updates to that release answer ready.
- `_agent-runtime.nix` splits `passthru.base` and `passthru.sources` as a plain
  union (`xtask_local` overlays both outside the store). Bump pins only within
  the channel's major (exit 6 otherwise); verify `macro-box-image-runtime-settings`.

## Gotchas

- No CI builds these: build the `.#checks.x86_64-linux.macro-box*` you touched. Local
  Docker runs need `--tmpfs /run`, or systemd hides `/run/macro/enrollment.json`.
- import-tree imports every `.nix` under `nix/`; helpers start with `_`.
- Units are NixOS options only; copied/rewritten `environment.etc` files need a `mode`.
- Images update by replacing the root disk, never `nixos-rebuild`: persist on `/home`.
  Sandboxed units reach it with `ProtectHome=tmpfs` + `BindPaths`.
- Every computer can read the golden snapshot's memory: nothing making a long-lived
  secret runs before `macro-restore`; only root reaches MMDS. Resumes jump clocks:
  `WatchdogSec=0`.
- Kernel loads no modules: edit `kernel/macro-box.fragment`, run `kernel/update.sh`.
- Screen take-over enforces two fail-closed gates (`macro_agent_gate.py`): X
  display (`macro-agent-xgate.py`) and browser DevTools (`macro-agent-cdpgate.py`
  on `:9223` → Chromium `:9224`, blocking `Input.*`). Firewall blocks `macro-agent`
  from `:5900/:9222/:5901/:6011/:9224`.
- `agent.env` is a systemd credential, never process env; browser network/proxy
  creds never enter its sandbox. `start-agent` rewrites `.git/config` each boot.
- macrod runs as `macro`; never write `~/.claude/.credentials.json` (`claude-wrapper`
  maps harnessd's cred to `CLAUDE_CODE_OAUTH_TOKEN`). No `managed-mcp.json`, no lxcfs.
- Runtime updater fetches only from enrollment's bucket (`/var/lib/macrod/runtime-bucket-url`,
  else deployed S3; plain http only for LocalStack). Exit codes: 0 applied, 1 refused,
  2 rolled back, 3 rollback failed, 5 busy, 6 incompatible (5/6 change nothing).
  A refusal prints `macro-agent-runtime-reason=`. `submit-install` installs a new
  computer's first runtime (download, digest, extract, select; no drain or
  restart) and refuses once the agent ran or a runtime is selected.
- Update `outputHash` in `_agent-runtime.nix` on `packages/teammate/bun.lock` edits;
  starter deps or `muppetApi` bumps need a new runtime major; never edit published records.
- Teammate Home Manager (`_home.nix`, `_macro-base/`, `home-*` units):
  `docs/architecture/teammate-home-manager.md`; verify `macro-box-home`.
- Match ACP adapter to `claude_code.rs`, run `claude-agent-acp/lock.sh`; herdr matches `Cargo.toml`.
- Guest daemon: `macro.box.agent.guest.enable` (off, dark); its Rust transaction shares the script's files; verify `macro-box-guest`.
