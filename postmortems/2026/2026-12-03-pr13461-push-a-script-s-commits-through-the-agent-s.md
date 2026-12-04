---
pr: 13461
title: "fix(teammate): push a script's commits through the agent's process"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/AGENTS.md"
  - "packages/teammate/behavior/capabilities/heartbeat/context.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/land.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/live.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/remote.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/remote.test.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): push a script's commits through the agent's process

[#13461](https://github.com/macro-inc/macro/pull/13461), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A teammate's commit from a capability script failed to push with "remote wouldn't authenticate". Capability scripts and the model's tool host run inside bwrap, which hides `/run/credentials/macro-agent.service`. The repository's credential helper is `git-credential-agent /run/credentials/macro-agent.service/agent.env`, so inside the sandbox it found no file, answered nothing, and every fetch and push from a script failed. Git that the agent's own process runs (the heartbeat) is outside the sandbox and worked: the heartbeat pushed those commits within about a minute each time.

Evidence on dev:
- Six times between 21:23 and 21:56Z, `agent.git.commit` from `.scripts/*.ts` succeeded and `agent.git.push` failed in about 60 ms, at the fetch (`agent.repository.pull` `fetch-failed`). Example trace: `df44dd74104d164c7a825e1c16651de0`.
- The heartbeat's `agent.repository.commit` then reported `pushed`.
- Token rotation was ruled out (enrollment generation 1). A URL mismatch was ruled out too: the heartbeat uses the same helper.

## Fix

- **A script's fetch or push runs in the agent's process,** over its existing local relay route (`/local/git/run`), only as a fetch or push to the agent's own remote with a small set of options. This also fixes `heartbeat.land` and accepting a brain migration, which fetched or pushed from scripts the same way.
- **No relayed push can rewrite `main`.** A forced push or delete must name each branch as `refs/heads/<name>`, never `main`. Short names such as `heads/main`, a bare `HEAD` or no refspec are refused. Refusals and relay failures come back as a failed git result (exit 128). Landing deletes its merged branch by full ref name.
- **Tracing:** `agent.git.relay` on the script side and `agent.git.remote` on the agent side join one trace.
- **Tests:** a reproduction of the failure, refusal cases, and the handlers' fake. `AGENTS.md` updated.

Runtime-side: this reaches computers with the next agent image.

Not fixed here: the sandbox mounts the workspace read-write, so a script can edit `.git/config` (for example `credential.helper` or `core.fsmonitor`), and the heartbeat's git, which can read the credentials, then runs it. This route only makes that happen sooner. `AGENTS.md` says the allowlist is not a sandbox boundary; binding `.git/config` read-only needs its own change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts`
- `packages/teammate/behavior/capabilities/heartbeat/test/remote.test.ts`

## Prior art

_not recorded_
