---
pr: 13490
title: "fix(teammate): don't let a script's .git config run code with the agent's credentials"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates.md"
  - "nix/macro-box/AGENTS.md"
  - "nix/macro-box/files/start-agent"
  - "nix/macro-box/files/test-start-agent.sh"
  - "packages/teammate/AGENTS.md"
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/context/voice.ts"
  - "packages/teammate/behavior/capabilities/calls/test/brain.test.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/context.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/live.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/repository.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/sandbox.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/trust.test.ts"
  - "packages/teammate/behavior/context/index.ts"
  - "packages/teammate/behavior/context/startup.ts"
  - "packages/teammate/behavior/context/test/startup.test.ts"
  - "packages/teammate/commands.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): don't let a script's .git config run code with the agent's credentials

[#13490](https://github.com/macro-inc/macro/pull/13490), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Capability scripts run in a sandbox that hides the agent's credentials, but the agent's workspace, a git repository, was mounted read-write. A script could write `.git/config` or hooks, for example:
- a credential helper or fsmonitor;
- an askpass, editor or pager;
- a hook;
- an `insteadOf` or proxy rewrite;
- an include.

The agent's own process runs git outside the sandbox with access to the repo token (the heartbeat, and since #13461 a script's relayed fetch and push), so it would run that program with the credentials or send the token elsewhere.

## Fix

- **`agentGit`** runs every git command the agent's process runs, with:
  - **pins:** settings that name a program (hooks, fsmonitor, editors, askpass, signing and signature checks, upstream writes); submodule recursion off.
  - **pins on a computer:** only the launcher's credential helper (an empty entry first drops every other one), only the agent's remote URL, no proxy or resolve override, TLS verified (also URL-scoped), no global config, `GIT_COMMON_DIR` set to the checkout's `.git`, and only the remote's own scheme.
  - **`guardRemote`:** refuses a fetch or push whose URL the config rewrites, or that names another remote.
  - **`guardSubmodules`:** refuses adds while a nested repository is staged.

  #13461's relay route runs through it too.
- **`start-agent`:**
  - It exports `AGENT_GIT_REMOTE_URL` and `AGENT_GIT_CREDENTIAL_HELPER` from the helper it already builds, so there is one source.
  - It rewrites `.git/config` on every boot to what git needs, because a filter or merge driver named by `.gitattributes` can't be pinned away.
  - It removes `.git/commondir` and ignores the global config.
- **Sandbox:** the checkout and its `.git` are bound onto themselves, and `.git/config` and hooks are read-only. Script commits, branch deletes and worktree add/remove still work.
- **Tests:**
  - `trust.test.ts`, against an HTTP remote behind the token with the image's real `git-credential-agent`: with a hostile config, a heartbeat push and a script's relayed push land only on the real remote, the token goes only there, the other server receives nothing, and nothing the config names runs.
  - Also: an `insteadOf` redirect, a planted `commondir`, a staged nested repository and an option before the command all fail closed.
  - A real-bwrap test: a child can't write the config or hooks, or move `.git`, and still commits.
  - `start-agent` boot test B15.
- **Docs:** `packages/teammate/AGENTS.md` and `nix/macro-box/AGENTS.md`.

The runtime part ships with the runtime. The `start-agent` part needs a new agent image; until then the runtime pins only the program settings, and nothing breaks. The macro-box VM and Docker tests boot `start-agent` and should run in CI.

Not covered here: the checkout's `cli.ts` is code a script can edit, and it runs outside the sandbox on the next start. Land's `bun run check` also runs agent-written code outside the sandbox.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/calls/test/brain.test.ts`
- `packages/teammate/behavior/capabilities/heartbeat/test/trust.test.ts`
- `packages/teammate/behavior/context/test/startup.test.ts`

## Prior art

_not recorded_
