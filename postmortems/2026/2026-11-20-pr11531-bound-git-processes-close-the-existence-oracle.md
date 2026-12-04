---
pr: 11531
title: "fix(agent-git): bound git processes, close the existence oracle, clean up failed creates"
date: 2026-11-20
area: "agent-git"
crates:
  - "agent_git"
  - "agent_harness_service"
  - "team_agents"
paths:
  - "Cargo.lock"
  - "crates/agent_git/AGENTS.md"
  - "crates/agent_git/Cargo.toml"
  - "crates/agent_git/src/domain.rs"
  - "crates/agent_git/src/domain/git_slots.rs"
  - "crates/agent_git/src/domain/models.rs"
  - "crates/agent_git/src/domain/ports.rs"
  - "crates/agent_git/src/domain/service.rs"
  - "crates/agent_git/src/domain/service/test.rs"
  - "crates/agent_git/src/inbound/http.rs"
  - "crates/agent_git/src/outbound/bare_repo_store.rs"
  - "crates/agent_git/src/outbound/git_http_backend.rs"
  - "crates/agent_git/src/outbound/git_http_backend/test.rs"
  - "crates/agent_git/tests/smart_http.rs"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "services/agent_harness_service/src/agent_git.rs"
severity: user-facing
source: backfilled
---

# fix(agent-git): bound git processes, close the existence oracle, clean up failed creates

[#11531](https://github.com/macro-inc/macro/pull/11531), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The agent git service still had open findings from its security review:

- `git http-backend` ran with no deadline, no cap on fetch request bodies, and no concurrency limit. A leaked repo token could open hundreds of slow fetches and pin a git process each, on every replica. A push that trickled its body held the repo's advisory lock forever, so voice changes and agent removal waited behind it.
- Existence oracle: a missing repo answered 401, but with the rollout off it answered 404 (before any credential check), and a logged-in non-admin got 403. Either one showed that an agent's repo exists.
- A create whose row write failed left the new repo directory behind with no row. The invite flow also only undid a repo after `create` returned, so a create whose answer was lost was never undone.

## Fix

- **Git process bounds** (`GitProcessLimits`, per replica, in memory): at most 32 git requests at once, 4 per repo; otherwise 503 with `Retry-After`. Fetch (upload-pack) request bodies are capped at 8 MiB as sent (gzip counts compressed).
- **Hold for the process's lifetime**: the slot and a push's repo lock now travel to the backend as a `GitHold`, which it drops when git exits or is killed. Before, they lived in the response body, so a client that stopped reading kept them, and one that disconnected early released the lock while receive-pack was still writing.
- **Deadline**: every git process runs in its own process group. After `GIT_REQUEST_DEADLINE` (10 min), or when its task is dropped at shutdown, the whole group is killed. That ends the response and releases the hold. Auto gc and maintenance after a push run in the foreground (`gc.autoDetach`/`maintenance.autoDetach` off), so the kill covers them too. The span records `git.rejected_reason = "deadline"`.
- **Fetch rate limit, chosen mechanism**: the task asked for a fetch rate limit. This PR bounds fetches by concurrency plus the deadline, not with a per-minute budget. A Postgres token bucket like the push one would need a migration and a database write on every clone. With these bounds, a leaked token gets at most 4 git processes per repo per replica, each for at most 10 minutes.
- **Existence oracle**: when the rollout is off, or the caller is a non-admin user, the answer is now the same 401 as for a missing repo. Only an admin's push still gets 403, and only with the rollout on. The rollout is checked after the credential, so its latency doesn't reveal to an unauthenticated caller that a repo exists.
- **Orphaned directories**: `RepoStore::create_repo` now reports whether it created the directory. If the row write then fails, `create_repo` removes that directory while it still holds the repo lock (a directory that already existed is kept). `team_agents` now marks the repo for undo before calling `create`.

Already on main and unchanged here: rejecting gzip pushes plus `receive.maxInputSize`, fsck on received objects, the per-repo push lock, and no sudo on agent computers. Out of scope: directories left by a `"User"` row cascade, and `.staging-*`/`.deleted-*` directories left after a crash.

Known limits, not changed here: git does not retry a 503 by itself. A create whose row commit succeeds but whose reply is lost now leaves a row with no directory, which `ensure` or the invite's undo repairs.

Task: MACRO-4865 (https://macro.com/app/task/01a1add7-2f88-7538-b6f8-e30a8b66a8b1)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent_git/tests/smart_http.rs`

## Prior art

_not recorded_
