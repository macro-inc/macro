---
pr: 14177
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
  - "crates/hosted_runtimes/src/domain/fakes.rs"
  - "crates/hosted_runtimes/src/domain/guest/command.rs"
  - "crates/hosted_runtimes/src/domain/operator.rs"
  - "crates/hosted_runtimes/src/domain/ports.rs"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
  - "crates/hosted_runtimes/src/outbound/pg/guests.rs"
  - "crates/hosted_runtimes/src/outbound/pg/test.rs"
  - "crates/hosted_runtimes/src/outbound/pg/test/guests.rs"
  - "crates/macro_db_client/migrations/20261206000000_hosted_runtime_harness_backfill.sql"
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

[#14177](https://github.com/macro-inc/macro/pull/14177).

## Symptom

Two symptoms on agent computers cut over to the guest daemon:

- A captcha the agent handed to its owner came without the screen take-over
  link. Nothing failed loudly: the agent just had no `screen` link to give.
- The web app's screen view couldn't find the computer behind the screen
  (`route-views.tsx` matches `computer.harnessId`), so the controls that
  need the computer, such as Turn on, had nothing to act on.

## Root cause

After the cut-over, `hosted_runtime.harness_id` stayed NULL on agent
computers. macrod's connect recorded it (`set_harness`), and agent computers
on the guest daemon run no macrod. The guest's claim never recorded it in
macrod's place. The `harnesses` row the enrollment pairs for the computer
still existed, so the id was available.

The captcha lost its link the same way. It builds the link from
`state/harness-id`, which the harness wrote over the fleet's exec after a
harnessd connect (`record_harness`). On these computers that write never
happened, and #14175 then deleted the writer.

## Fix

- A granted guest claim records the computer's live harness in the claim's
  transaction, the one its enrollment paired (`harnesses.computer_id`, not
  released).
- A migration backfills `hosted_runtime.harness_id` from that row where it
  is NULL. Rerunning it changes nothing.
- The Claude sign-in refresh now reads only a person's computers
  (`awake_person_computers`). Agent computers rejoin the awake list, and
  they have no harnessd to ask.
- A new guest command, `screen.identify { harnessId }`, with its own
  capability so the protocol version stays the same. The harness sends it
  on every connect, and the daemon writes the id plus a newline to
  `state/harness-id` through the agent home's safe replace.

## How it was found

Reading the cut-over code: `record_harness` was deleted and the captcha still
read its file. A dev database showed `harness_id` NULL on cut-over computers
whose `harnesses` rows were live.

## Prevention

- pg tests:
  - a granted claim records the live harness, and a refused claim records
    nothing;
  - the backfill fills only a NULL harness from a live row and is idempotent;
  - the sign-in refresh leaves agent computers out.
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
