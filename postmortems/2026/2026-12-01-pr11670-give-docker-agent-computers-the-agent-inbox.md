---
pr: 11670
title: "fix(macro-box): give Docker agent computers the agent inbox"
date: 2026-12-01
area: "macro-box"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/agent_env.rs"
  - "crates/coding_agent_worker/src/agent_env/test.rs"
  - "docs/architecture/firecracker-computers-security.md"
  - "docs/design/agent-teammates.md"
  - "nix/macro-box/AGENTS.md"
  - "nix/macro-box/_agent-inbox.nix"
  - "nix/macro-box/_firecracker-restore.nix"
  - "nix/macro-box/_firecracker-test.nix"
  - "nix/macro-box/_guest.nix"
  - "nix/macro-box/_vm-test.nix"
  - "nix/macro-box/files/test-docker-agent-inbox.sh"
severity: user-facing
source: backfilled
---

# fix(macro-box): give Docker agent computers the agent inbox

[#11670](https://github.com/macro-inc/macro/pull/11670), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A local Docker agent computer never got its agent environment. The inbox
that macrod stages `ApplyAgent` in (`/run/macro-agent-inbox`) and the root
unit that installs it as `/var/lib/macrod/agent.env` existed only in the
Firecracker restore. On Docker, macrod refused every `ApplyAgent` ("is
absent: this computer runs no agent"), so `macro-agent.service` never
started.

## Fix

- New `nix/macro-box/_agent-inbox.nix`, imported by `_guest.nix`, so every
  backend gets it. It holds the inbox, `macro-agent-apply.path`/`.service`
  and `macro-agent.target`. The apply unit still touches the inbox only as
  macro via `setpriv` and installs 0600 macro, but it changed on the way
  (Firecracker runs it too):
  - it claims the staged file by renaming it to `agent.env.claimed`, so an
    environment is installed whole or not at all, and removes it after (main
    emptied it in place);
  - a file over 64 KiB is refused, not cut at 64 KiB;
  - it retries a late environment up to 8 times and is bounded at 30 s, and
    its path unit also fires on `PathExists`, so a refused claim never
    wedges it.
- New option `macro.box.role` (`person` | `agent` | null). Its default is
  `agent` with `agentMode` and `person` without. The Docker agent image is
  always an agent's (DockerFleet picks the image by the enrollment's
  role), so it creates the inbox with tmpfiles at boot and starts
  `macro-agent.target` from `multi-user.target`. Firecracker sets null:
  `macro-restore` still decides, writes `/run/macro/role` and creates the
  inbox. The person Docker image has no inbox, so its macrod still refuses.
- Tests:
  - `_vm-test.nix`: the agent-mode VM has the inbox from boot, and an
    environment staged there is installed and starts the agent.
  - `_vm-test.nix`: the person image has no inbox or apply unit, and a
    person computer's macrod refuses an `ApplyAgent` from the fake Macro.
  - `_firecracker-test.nix`: on a person restore, the apply unit refuses
    even an inbox made by hand. The fake Macro is stopped before the
    symlink case, because its re-sent `ApplyAgent` on reconnect raced that
    case.
  - New `files/test-docker-agent-inbox.sh`: runs both locally built Docker
    images the way DockerFleet does, with the fake Macro inside each one.
    The agent's macrod stages the environment, it is installed as
    `agent.env` (0600 macro) and `macro-agent` starts; the person's macrod
    refuses it. Images load under a throwaway tag, never `:latest`.
- Docs: `nix/macro-box/AGENTS.md`, `crates/coding_agent_worker/AGENTS.md`
  the computers security doc, and the agent teammates design (it still
  said enrollment writes `agent.env`).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `nix/macro-box/_firecracker-test.nix`
- `nix/macro-box/_vm-test.nix`

## Prior art

_not recorded_
