# nix/macro-box

## What it is

The Macro computer guest: one NixOS configuration (macrod, harnessd, Claude
Code, herdr, Chromium on Xvnc + Openbox, Docker, nix-ld) shipped as a
Firecracker microVM image restored from a golden snapshot, and as a Docker
image with systemd as PID 1 for the dev-only DockerFleet.

## Start here

- `_guest.nix`: the whole machine as one module; `macro.box.*` options.
- `_firecracker.nix`, `_firecracker-restore.nix`, `files/macro-restore`: the
  microVM image and the host contract (MMDS identity, `/home` volume, wake).
- `_agent.nix`, `_agent-inbox.nix`, `_agent-runtime.nix`: the agent teammate's
  sandboxed units, its environment inbox, and its prebuilt `node_modules`.
- `files/start-agent`, `files/agent-browser-*`: agent boot/rollback and the
  residential-proxy browser network.
- `macro-box.nix`: flake outputs (`.#macro-box-docker`,
  `.#macro-box-agent-docker`, `.#macro-box-firecracker`,
  `.#macro-agent-runtime`) and checks; `_container.nix` is the Docker variant.

## Boundaries

- Host side: `services/firecracker_guest_agent_service`, `crates/harnessd`,
  `crates/team_agents` (browser network leases); runtime: `packages/muppet`,
  `packages/teammate`, `packages/starter-agent`.
- macrod and harnessd come from `.#macro-box-macrod` / `.#macro-box-harnessd`
  (`nix/cloud-storage.nix`), built in a workspace pruned to their closure.

## Checks

No CI job builds these; run the ones you touched by hand.

- `nix build .#checks.x86_64-linux.macro-box` (person, agent, data-disk and
  browser-network VMs)
- `nix build .#checks.x86_64-linux.macro-box-firecracker-restore`
- `nix build .#checks.x86_64-linux.macro-box-desktop` (computer-use-linux)
- `nix build .#checks.x86_64-linux.macro-box-boot` (`files/test-start-agent.sh`)
- `nix build .#checks.x86_64-linux.macro-box-agent-xgate`,
  `...-claude-wrapper`, `...-claude-agent-acp`
- Docker: `files/test-docker-agent-inbox.sh <agent image> <person image>`;
  `tests/runtime-bundles/run.sh [image]` for runtime update transactions.
- Local Docker run needs `--tmpfs /run`, or systemd hides the enrollment
  bind mount at `/run/macro/enrollment.json`.

## Gotchas

- import-tree imports every `.nix` under `nix/`; helpers start with `_`.
- Units are NixOS options only: `/etc/systemd/system` is read-only, and
  `environment.etc` files that are copied or rewritten need a `mode`.
- Images update by replacing the root disk, never `nixos-rebuild`; anything
  that must survive lives on the `/home` data disk. Sandboxed units reach it
  with `ProtectHome=tmpfs` + `BindPaths` (`ProtectHome=yes` hides it).
  `_vm-test.nix` re-declares that mount because test VMs replace `fileSystems`.
- Every computer can read the golden snapshot's memory: nothing that makes a
  long-lived secret may run before `macro-restore`, and only root reaches MMDS.
- A resume jumps the clocks, so every unit has `WatchdogSec=0`.
- The Firecracker kernel loads no modules: add needs to
  `kernel/macro-box.fragment` and rerun `kernel/update.sh`.
- `agent.env` is a systemd credential, never process env; the browser network
  key and proxy credentials never enter the agent's sandbox.
- `start-agent` rewrites `.git/config` every boot: git outside the sandbox
  runs whatever config the agent wrote.
- macrod runs as `macro` (Claude Code refuses permission bypass as root).
  Never write `~/.claude/.credentials.json`: `files/claude-wrapper` maps
  harnessd's credential to `CLAUDE_CODE_OAUTH_TOKEN`.
- After `packages/teammate/bun.lock` changes, update `outputHash` in
  `_agent-runtime.nix`. Changing the starter's dependency fields or
  `muppetApi` needs a new runtime major; never edit or delete a published
  runtime release record in the bucket.
- The ACP adapter version must match macrod's pin in
  `crates/coding_agent_worker/src/tui/agent_catalog/claude_code.rs`; run
  `claude-agent-acp/lock.sh` after changing it. herdr's flake tag must match
  its `Cargo.toml` version.
- No `managed-mcp.json` (it blocks macrod's forwarded servers) and no lxcfs.

## Related

- Docs: `docs/architecture/firecracker-computers.md`,
  `docs/architecture/firecracker-computers-security.md`,
  `docs/runbooks/firecracker-computers-rollout.md`
