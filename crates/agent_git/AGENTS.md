# agent_git

## What it is

One bare git repo per agent teammate, served over smart HTTP behind Macro auth,
plus the internal create/ensure/delete API and its client. Create seeds the repo
from `packages/starter-agent/` (embedded by `build.rs`) with one commit on
`main`, and returns a new `mrt_` repo token once.

## Start here

- `src/domain/service.rs`: every access and limit decision.
- `src/outbound/git_http_backend.rs`: the `git http-backend` CGI bridge.
- `src/client.rs`: `AgentGitClient` for provisioning callers.
- `build.rs`: what of the starter template is embedded.
- `tests/smart_http.rs`: real `git clone`/`push` against the service.

## Scope

- Owns: `agent_repos`, `agent_job_index`, `teammate_repo_migration`,
  `agent_repo_clone_tokens`, the repo directories, repo and clone tokens.
- Not here: the agent account → `crates/team_agents`; team roles →
  `crates/teams`; the teammate runtime → `packages/teammate`; brain migrations
  are only indexed here after each push (`IndexAfterPush`), never run.

## Boundaries

- Used by: `services/agent_harness_service` (composition root
  `services/agent_harness_service/src/agent_git.rs`, under `/agent-git`); provisioning through
  `client::AgentGitClient` with `default-features = false, features = ["client"]`,
  so callers need no storage volume.

## Recipes

- Brain migration operator CLI:
  `cargo run -p agent_git --features cli --bin brain-migrations`.

## Checks

- `cargo test -p agent_git` (`SQLX_OFFLINE` unset; `git` on `PATH`; point
  `TMPDIR` at a roomy disk if `/tmp` is small).
- `nix build .#checks.x86_64-linux.pruned-deploy-src-starter-agent`: full and
  pruned service sources keep every template file. Keep the template in both
  Nix sources.

## Gotchas

- Credentials: Basic password = repo token (read and push, own repo only) or a
  single-use, 10-minute clone token (read only); otherwise a team admin's Macro
  credential reads only. Missing repos, bad tokens, non-admins and the rollout
  off all answer the same 401; only an admin's push is 403.
- Clone tokens are served as protocol v0 and spent atomically at the first
  upload-pack, so shallow or partial clones fail; the copied command is a full
  clone. Token rows are the audit trail and outlive the repo (no foreign keys).
- Tokens and digests use `agent_credentials` newtypes (redacted Debug,
  constant-time equality); parse them at every boundary.
- The `enable-agent-teammates` rollout is evaluated for the repo's creator,
  never the agent's own account (PostHog targeting never matches it).
- A seed without `creator_id` is refused: an agent without an owner obeys nobody.
- Create builds and packs on local scratch disk, then renames a `.staging-*`
  copy into place on EFS; building there directly costs ~13 s of round trips.
- Delete removes the directory before the row; the `"User"` cascade alone
  leaves the directory behind. `POST /internal/repos/ensure` repairs a row
  without storage without rotating a live credential.
- Every replica serves every repo from one EFS volume: receive-pack, create,
  ensure and delete hold the repo's Postgres advisory lock (`PgRepoLock`).
  Push rate limits live in the `agent_repos` row, shared by replicas.
- Git process limits (`GitProcessLimits`): 32 requests per replica, 4 per repo,
  else 503; each git runs in its own process group, killed after 10 minutes or
  at shutdown, with gc and maintenance in the foreground so the kill covers them.
- git runs with a cleared environment so `APP_SECRETS_JSON` never reaches it.
- Voice and profile writes (`/internal/repos/{id}/voice`, `/profile`) commit
  with plumbing on a private index, never a work tree, so committed symlinks
  are never followed; they swap `main` with `update-ref <new> <old>`.
- `agent_git.transfer` spans record byte counts and fixed failure categories by
  SHA-256 repo identity; never export CGI stderr or raw repository paths.
- CGI pumps run on the composition root's `TaskTracker`; drain it after HTTP
  shutdown.

## Related

- Docs: `docs/design/agent-teammates.md` · `docs/design/brain-migrations.md`
- `crates/team_agents/AGENTS.md`
