# agent_git

## What it is

Agent teammates (`docs/design/agent-teammates.md`, "The repo"): exactly
one bare git repo per agent user, served over smart HTTP behind Macro auth,
plus the internal create/delete API and its client.

## How it works

`POST /internal/repos` creates the bare repo from the starter agent
(`packages/starter-agent/`), with one initial commit on `main`: the
template's files, `agent.json` rendered from `agent.example.json` (owner =
the seed's `creator_id`, `me` = the agent's user id, its name and email), and
`config/persona.json` (the invite's job and personality, as data; the
teammate package words it) when the invite gave either (none means the agent
asks its owner). No prompt text is rendered here. It upserts the
`agent_repos` row with the SHA-256 of a new `mrt_` token, returned once. Git
requests (`/{agent_user_id}.git/...`, id percent-encoded) go through
`AgentGitService::serve_git`, which authorizes, enforces limits, and hands the
request to `git http-backend` (CGI, both bodies streamed).

`core/build.rs` recursively embeds every file under the template, watching
directories so additions and removals rebuild it, and skips what only the
monorepo checkout has (`node_modules`, `.scripts*`, `.worktrees`, the
workspace `biome.jsonc`); symlinks (`CLAUDE.md`) are embedded as their
target's contents, and executable bits are kept. The HTTP clone test verifies
every rendered file is seeded with its contents. A seed without a
`creator_id` is refused: an agent without an owner obeys nobody. Keep the
template in both full and per-service filtered Nix sources. The template is
only the agent's own repository; its code is `packages/teammate`, which the
image places in `node_modules`.

Brain migrations (`docs/design/brain-migrations.md`) ship in the teammate
runtime (`packages/teammate/.migrations`); the teammate asks its owner, then
applies, adapts or declines each and records its answer in its repository as
`.migrations/<NN>/MIGRATION.md`. This crate never runs or asks for them: after
every accepted push, `IndexAfterPush` re-reads the records whose blob changed
into `teammate_repo_migration` (an index of the repos). Internal, read-only
routes: `/internal/repos/{id}/migrations` and
`/internal/brain-migrations/{n}/unanswered`; the operator CLI is
`cargo run -p agent_git_cli --bin brain-migrations`.

## Start here

- `core/src/service.rs`: every access and limit decision.
- `outbound/src/git_http_backend.rs`: the CGI bridge.

## Scope

- Owns: `agent_repos`, `agent_job_index`, `teammate_repo_migration`, the
  repo directories, repo tokens.
- Not here: creating the agent account → `crates/agents/team_agents`; team roles →
  `crates/accounts/teams` (read through `TeamRepository`).

## Boundaries

- Used by: `services/agent_harness_service` (composition root, `services/agent_harness_service/src/agent_git.rs`,
  under `/agent-git`); agent
  provisioning through `client::AgentGitClient` (`default-features = false,
  features = ["client"]`), so callers need no storage volume.

## Checks

- `TMPDIR=/home/wolf/tmp cargo test -p agent_git_core -p agent_git_inbound -p agent_git_outbound -p agent_git_cli` (`SQLX_OFFLINE` unset; needs
  `git` on `PATH`). `cli/tests/smart_http.rs` runs real `git clone`/`push`.
- `nix build .#checks.x86_64-linux.pruned-deploy-src-starter-agent` verifies
  that full and pruned service sources preserve every template file.

## Gotchas

- Repo tokens and stored SHA-256 digests use `agent_credentials` newtypes.
  Parse at HTTP/client/database boundaries; Debug redacts both, and ordinary
  equality compares fixed-length secrets and digests in constant time. Wire
  tokens remain strings.
- Credentials: HTTP Basic password = repo token (read and push, own repo
  only); otherwise a Macro user credential (cookie, bearer, or
  `x-macro-user-api-key`, e.g. via `git -c http.extraHeader=...`) of a team
  admin or owner reads only. Missing repos, bad tokens, non-admin users and
  the rollout off all get the same 401; the rollout is checked after the
  credential, so an unauthenticated caller costs no flag evaluation. Only an
  admin's push, with the rollout on, is 403.
- Clone tokens ("Clone brain"): `POST /clone-tokens` (Macro user credential,
  `clone_token_router`, the only route with CORS: the web app calls it) mints
  an `mct_` token for a team admin or owner, with the rollout on; anyone else
  and a missing repo get 404. HTTP Basic password = clone token: read only,
  that repo only, for `CLONE_TOKEN_TTL` (10 min). Its requests are served as
  protocol v0 (`Git-Protocol` dropped), so a fresh clone is the ref
  advertisement plus one upload-pack, and that upload-pack spends the token
  atomically as it starts (after its process slot): strictly single use, and
  a clone that fails after it needs a new token. So a shallow (`--depth`) or
  partial (`--filter`) clone, which needs more than one upload-pack, fails
  after the first; the copied command is a full clone. A clone token works
  only while its minter is still an admin of the team. It is looked up
  before the repo, so a missing and an existing repo cost a caller the same
  queries; a spent or expired token its holder presents is told so
  (`CloneTokenUsed`), anything else is the usual 401. git keeps the URL as
  the clone's `origin`; a later fetch with it fails, since it is spent.
  `agent_repo_clone_tokens` keeps only the digest; its rows (minted_by,
  minted_at, expires_at, spent_at) are the audit trail and outlive the repo
  (no foreign keys). Git request spans record `git.credential`.
- Creating again for the same team keeps the repo and replaces the token
  (explicit re-key); another team is 409.
- A create builds the repo on local scratch disk (`tempfile`, under
  `TMPDIR`), packs it (`git repack -a -d`), and copies the ~11 files under a
  `.staging-*` name on the volume before renaming it into place. On EFS each
  file create, rename and unlink is a round trip; building the work tree and
  a loose object per template file there cost ~1,500 of them (~13 s).
- Directories are `<sha256(user id)>.git`. Delete removes the directory before
  the row; the `"User"` cascade alone leaves the directory behind. A create
  whose row write fails removes the directory it just made (not one that was
  already there); a commit whose reply was lost leaves a row without a
  directory, which `ensure` or the invite's undo repairs.
- Push limits: size is measured before each push (refused at the cap, and one
  push may not carry more than the remaining room); the rate limit is a
  token bucket in the repo's `agent_repos` row (`push_tokens`), shared by
  every replica.
- Every replica serves every repo from the same EFS volume. A receive-pack
  holds the repo's Postgres advisory lock (`PgRepoLock`: a session of its own,
  closed on drop) until its response ends; create, ensure and delete take the
  same lock. git's own lockfiles stay as the second guard.
- Receive-pack rejects every Content-Encoding with 415; the remaining quota is
  also passed to git as `receive.maxInputSize`. Both receive/transfer object
  fsck checks are enabled through process config.
- Git process bounds (`GitProcessLimits`, per replica, in memory): 32 git
  requests at once, 4 per repo, else 503 with `Retry-After` (git itself does
  not retry it). The slot, and a push's repo lock, are a `GitHold` the backend
  drops when git exits, not when the response does. Fetch (upload-pack)
  request bodies are capped at 8 MiB as sent, so gzip counts compressed. Every
  git process runs in its own process group, killed with it after
  `GIT_REQUEST_DEADLINE` (10 min) or when its task is dropped at shutdown. Auto gc
  and maintenance after a push run in the foreground (`gc.autoDetach` and
  `maintenance.autoDetach` off), so the group kill covers them. These bound fetches instead of a per-minute fetch budget, which
  would cost a Postgres write per clone.
- git runs with a cleared environment so `APP_SECRETS_JSON` never reaches it.
- `enable-agent-teammates` off for the repo agent's creator (the
  `creators` adapter, `agent_credentials::rollout`) makes the repo look absent
  (401) to every credential. Never evaluate it for the agent's own account: PostHog
  targeting never matches it.

- `POST /internal/repos/ensure` is internal-only recovery: supply the original
  persona token and seed. It inserts a missing row, validates team and token,
  and recreates missing storage without rotating a live credential or replacing
  an existing repo. Missing storage is reseeded; deleted pushed history needs
  a storage backup or recovery from the agent's working clone.

- The single service task serializes create, ensure and delete across their full
  database and filesystem mutations so recovery cannot publish storage after a
  concurrent deletion completes.

- `GET`/`PUT /internal/repos/{agent_user_id}/voice` (internal key) read and
  commit `config/voice.json` (`{"model":"aura-2-<name>-<language>"}`,
  `domain::voice::VoiceModel`) for a team the caller already authorized; another
  team is 409, a missing repo or an unreadable file is 404. The commit is built
  with plumbing on a private index (never a work tree), so symlinks the agent
  committed are never followed; a symlinked `config` refuses the write. It is
  swapped onto `main` with `update-ref <new> <old>` and rebuilt if a push landed
  first; saving the current voice commits nothing. A seed `voice` replaces the
  template's default file at creation.

- `PUT /internal/repos/{agent_user_id}/profile` (internal key) commits a team
  admin's rename (`agent.json`'s `name`) or job description
  (`config/persona.json`'s `jobDescription`; a missing or unreadable file
  starts afresh with an empty `personality`) for a team the caller already
  authorized, each as its own commit through the same plumbing as the voice,
  keeping every other key the agent wrote. Another team is 409, a missing repo
  404 (the client answers `false`: the persona seed carries the change), a
  missing or non-object `agent.json` 500.

`agent_git.transfer` retains its span through request/response streaming and
backend exit, records byte counts and fixed failure categories, and uses the
SHA-256 repository identity. Never export CGI stderr or raw repository paths.

The CGI request and process pumps use the composition root's `TaskTracker`;
close and drain it after HTTP shutdown before exiting the runtime. The service's
eight-second limit bounds only tracker draining after Axum's graceful shutdown,
not the service's whole shutdown. Git process completion cancels its stdin pump
so an unfinished client body cannot retain it.
