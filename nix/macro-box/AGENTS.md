# nix/macro-box

Macro computer guest: NixOS module (`_guest.nix`, `macro.box.*`) for Firecracker
snapshot microVMs (`_firecracker*.nix`, `files/macro-restore`) and dev DockerFleet.
Docs: `docs/architecture/firecracker-computers.md`,
`docs/runbooks/firecracker-computers-rollout.md`.

## Agent computers

- No macrod: `macro.box.role` (or `/run/macro/role`) picks `macro-person.target`
  (macrod-enroll, macrod, harnessd) or `macro-agent.target` (`teammate-guest`, the
  agent). Each role's units `ExecCondition` on `macro.box.roleIs`, so a host's
  restart of macrod's units is a no-op on an agent's computer.
- The image carries no runtime: `runtime.install` selects one under
  `/home/.macro-agent-runtime/current`, which `macro-agent` needs (a condition) and
  an image change resets at boot (`guest recover-runtime`, the daemon's
  `ExecStartPre`, which the agent is ordered after). `.#macro-agent-runtime` is
  what releases publish; `_agent-runtime.nix` splits `passthru.base`/`sources`.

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
- Bundles download only from the bucket the daemon's claim records
  (`/var/lib/macrod/runtime-bucket-url`; none recorded, none downloads; plain http
  only for LocalStack).
- Update `outputHash` in `_agent-runtime.nix` on `packages/teammate/bun.lock` edits;
  starter deps or `muppetApi` bumps need a new runtime major; never edit published records.
- Teammate Home Manager (`_home.nix`, `_macro-base/`, `home-*` units):
  `docs/architecture/teammate-home-manager.md`; verify `macro-box-home`.
- Match ACP adapter to `claude_code.rs`, run `claude-agent-acp/lock.sh`; herdr matches `Cargo.toml`.
- Guest daemon (`teammates_admin guest`): `agent.deliver` writes `agent.env` and
  `browser-network.env`; its state is masked from the agent; verify `macro-box-guest`.
