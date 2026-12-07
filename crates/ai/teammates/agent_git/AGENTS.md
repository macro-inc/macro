# agent_git

One bare git repo per agent teammate, served over smart HTTP behind Macro auth.
Create seeds it from `packages/starter-agent/` (embedded by `build.rs`). Brain
migrations are only indexed here after each push, never run; operator CLI:
`cargo run -p agent_git_cli --bin brain-migrations -- --help` (requires
`--env <dev|prod>` for reads). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Checks

- `cargo test -p agent_git_core -p agent_git_inbound -p agent_git_outbound -p agent_git_cli` (`SQLX_OFFLINE` unset; `git` on `PATH`; point
  `TMPDIR` at a roomy disk if `/tmp` is small).
- `nix build .#checks.x86_64-linux.pruned-deploy-src-starter-agent`: keep the
  template in both Nix sources.

## Gotchas

- Credentials: Basic password = repo token (read and push, own repo) or a
  single-use 10-minute clone token (read); else a team admin's Macro
  credential reads only. Every refusal is the same 401; an admin's push is 403.
- Clone tokens are protocol v0, spent at the first upload-pack: shallow or
  partial clones fail. Token rows are the audit trail and outlive the repo.
- Tokens and digests use `agent_credentials` newtypes; parse at every boundary.
- `enable-agent-teammates` is evaluated for the repo's creator, never the
  agent's own account. A seed without `creator_id` is refused.
- Create builds on local scratch disk, then renames a `.staging-*` copy into
  place on EFS (building on EFS costs ~13 s of round trips).
- Delete removes the directory before the row; the `"User"` cascade alone
  leaves it behind. `POST /internal/repos/ensure` repairs a row without storage
  without rotating a live credential.
- Every replica serves every repo from one EFS volume: receive-pack, create,
  ensure and delete hold the repo's advisory lock (`PgRepoLock`). Push rate
  limits live in the `agent_repos` row.
- `GitProcessLimits`: 32 requests per replica, 4 per repo, else 503; each git
  runs in its own process group, killed after 10 minutes or at shutdown, with
  gc and maintenance in the foreground so the kill covers them.
- git runs with a cleared environment so `APP_SECRETS_JSON` never reaches it.
- Voice and profile writes commit with plumbing on a private index, never a
  work tree (symlinks are never followed), and swap `main` with
  `update-ref <new> <old>`.
- `agent_git.transfer` spans use SHA-256 repo identity; never export CGI stderr
  or raw repository paths.
- CGI pumps run on the host's `TaskTracker`; drain it after HTTP shutdown.

## Related

- `docs/design/agent-teammates.md` · `docs/design/brain-migrations.md` ·
  `crates/ai/teammates/team_agents/AGENTS.md`
