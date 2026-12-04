# nix/macro-box

The Macro computer guest: one NixOS module (`_guest.nix`, `macro.box.*`) shipped as a
Firecracker microVM image restored from a golden snapshot (`_firecracker*.nix`,
`files/macro-restore`) and as a systemd-PID-1 Docker image for the dev-only DockerFleet.
Docs: `docs/architecture/firecracker-computers.md`,
`docs/runbooks/firecracker-computers-rollout.md`.

## Image runtime pin

- The image ships the teammate runtime `image-runtime.json` pins (`_image-runtime.nix`
  builds its `sourceSha` via `builtins.getFlake`), not this tree's
  `.#macro-agent-runtime`, which `main` releases; newer ones arrive only by rollout.
- Copy `sourceSha`, `version`, `digest` and `drvPath` (evaluation checks it) from the
  release record. `version` is null only for a never-released commit; a released pin ships
  `identity`, so updating to that release answers already-ready.
- Bump only within the major the channels roll out (an older major refuses their releases:
  exit 6), then build `.#checks.x86_64-linux.macro-box-image-runtime-settings`; the VM test
  boots this tree's runtime instead.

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
- The kernel loads no modules: add needs to `kernel/macro-box.fragment`, run `kernel/update.sh`.
- `agent.env` is a systemd credential, never process env; browser network keys and proxy
  credentials never enter its sandbox. `start-agent` rewrites `.git/config` each boot.
- macrod runs as `macro`. Never write `~/.claude/.credentials.json`: `files/claude-wrapper`
  maps harnessd's credential to `CLAUDE_CODE_OAUTH_TOKEN`.
- The runtime updater fetches only from the enrollment's bucket
  (`/var/lib/macrod/runtime-bucket-url`, else the deployed S3 bucket; plain http only for
  LocalStack). Exit codes: 0 applied, 1 refused, 2 rolled back, 3 rollback failed,
  5 busy (retried), 6 incompatible; 5 and 6 precede the swap and change nothing.
- After `packages/teammate/bun.lock` changes, update `outputHash` in `_agent-runtime.nix`.
  Starter dependency fields or `muppetApi` changes need a new runtime major; never edit a
  published release record.
- Match the ACP adapter to macrod's pin
  (`crates/coding_agent_worker/src/tui/agent_catalog/claude_code.rs`), then run
  `claude-agent-acp/lock.sh`. herdr's flake tag matches its `Cargo.toml`.
- No `managed-mcp.json` (it blocks macrod's forwarded servers); no lxcfs.
