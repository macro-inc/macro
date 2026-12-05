---
pr: 0
title: "fix(teammates): give a cut-over agent computer the harness id its captcha take-over link needs"
date: 2026-12-05
area: "teammates"
crates:
  - "teammate_guest_protocol"
  - "teammates_admin"
  - "agent_harness_service"
  - "harnesses"
  - "hosted_runtimes"
  - "@macro-inc/teammate"
paths:
  - "crates/harnesses/src/domain/ports.rs"
  - "crates/harnesses/src/domain/service.rs"
  - "crates/hosted_runtimes/src/domain/guest/command.rs"
  - "crates/teammate_guest_protocol/src/command.rs"
  - "crates/teammate_guest_protocol/src/test.rs"
  - "docs/design/agent-teammates-captcha.md"
  - "docs/design/teammates-control-plane.md"
  - "nix/macro-box/_guest-daemon-test.nix"
  - "packages/teammate/behavior/capabilities/captcha/test/run.test.ts"
  - "services/agent_harness_service/src/computers.rs"
  - "services/agent_harness_service/src/computers/guest.rs"
  - "services/agent_harness_service/src/computers/guest/test.rs"
  - "services/agent_harness_service/src/computers/screen/guest_screen.rs"
  - "services/agent_harness_service/src/lib.rs"
  - "tooling/teammates_admin/src/guest/agent_home.rs"
  - "tooling/teammates_admin/src/guest/agent_home/screen.rs"
  - "tooling/teammates_admin/src/guest/agent_home/test.rs"
  - "tooling/teammates_admin/src/guest/commands.rs"
  - "tooling/teammates_admin/src/guest/commands/test.rs"
  - "tooling/teammates_admin/src/guest/test.rs"
severity: user-facing
source: written
---

# fix(teammates): give a cut-over agent computer the harness id its captcha take-over link needs

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

When an agent teammate on a computer cut over to the guest daemon handed a
captcha to its owner, the hand-off came without the screen take-over link.
Nothing failed loudly: the agent just had no `screen` link to give.

## Root cause

The captcha builds the link from `state/harness-id` in the agent's home. The
harness wrote that file over the fleet's root exec (`record_harness`), but
only after a harnessd connect. Agent computers on the guest daemon run no
harnessd, so the write never happened, and #14175 then deleted the writer
along with the other exec scripts. Nothing gave the agent the id another way.
The id itself still existed: each enrollment pairs a `harnesses` row for the
computer, and the screen's routes and the web app's links name that row.
`hosted_runtime.harness_id` is empty on these computers, but it is only the
back-pointer harnessd's claim records.

## Fix

A new guest command, `screen.identify { harnessId }` (a uuid), with its own
capability, so the protocol version stays the same. On every connect of a
guest that lists the capability, the harness sends the computer's live
harness, looked up by `computer_id`. The daemon writes the id plus a newline
to `state/harness-id`, the format the captcha already reads, through the
agent home's safe replace, and skips the write when the file already holds
the id.

## How it was found

Reading the cut-over code: `record_harness` was deleted and still had a
reader in the captcha.

## Prevention

- A harness socket test: a guest with the capability is sent its harness id
  on connect, and a guest without it is never looked up.
- Daemon tests for the file's contents, the skipped rewrite and a planted
  symlink.
- A captcha test that builds the link from the file as the daemon writes it.
- A guest-daemon VM test asserting the capability and the file.

## Prior art

- `bd719cc8c3b` (#14175): deleted `record_harness` with the other exec
  scripts. Before deleting a writer, find every reader of the state it wrote.
- [#14159](https://github.com/macro-inc/macro/pull/14159), [#14161](https://github.com/macro-inc/macro/pull/14161), [#14170](https://github.com/macro-inc/macro/pull/14170):
  the same cut-over pattern. A side effect of the old harnessd path was
  dropped, and the state it fed failed quietly.
