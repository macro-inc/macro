---
pr: 14189
title: "fix(teammates_admin): reconcile an interrupted runtime update once the guest serves, and fix the macro-box VM tests' drift"
date: 2026-12-05
area: "teammates_admin"
crates:
  - "teammates_admin"
  - "macro-box"
paths:
  - "tooling/teammates_admin/src/guest.rs"
  - "tooling/teammates_admin/src/guest/transaction.rs"
  - "tooling/teammates_admin/src/guest/transaction/test.rs"
  - "nix/macro-box/_agent.nix"
  - "nix/macro-box/_firecracker-restore.nix"
  - "nix/macro-box/files/macro-restore"
  - "nix/macro-box/_guest-daemon-test.nix"
  - "nix/macro-box/_firecracker-test.nix"
  - "nix/macro-box/_vm-test.nix"
severity: user-facing
source: written
---

## Symptom

When the teammate guest daemon died during a runtime update, its restart
stopped the agent, then sat in its unit's start for 100 s before the agent
came back, and left the update's journal behind. The macro-box VM tests, run
with KVM for the first time, also showed an agent computer restored after a
person's identity still running harnessd.

## Root cause

The daemon unit's `ExecStartPre` (`guest recover-runtime`) restarted the agent
after a daemon crash. The agent's unit is ordered after the daemon's, so its
restart job waited for the daemon's start, which waited for that restart:
both stalled until the restart's 100 s limit, and the recovery returned
without clearing the journal. Separately, `macro-restore` started the agent
role's target without stopping the person role's, so units started under an
earlier person identity kept running. Three VM test checks had drifted while
nothing ran them: fixture enrollments lacked `deployment.environment`, and a
cgroup path ignored that a dash nests a slice.

## Fix

`recover-runtime` now only does the boot recovery (restore the selection the
agent first starts on); after a daemon restart it leaves the journal, and
`guest serve` reconciles it once the unit has started, restarting the agent
then. An agent restore stops `macro-person.target`, whose macrod and harnessd
units are now part of it. The fixtures name their deployment, and the slice
check asks systemd for the slice's cgroup.

## How it was found

The new KVM VM test job (PR #14181) on this branch: "a transaction interrupted
by the daemon's death is rolled back at its next start" timed out with the
journal still present, and the restore test found harnessd active.

## Prevention

A unit test covers a restarted daemon: its pre-start recovery restarts nothing
and leaves the journal, and `serve`'s recovery rolls back. The VM tests now
run in PR CI with KVM.

## Prior art

#14182 (the same lesson: the daemon's behaviour under its real unit is only
proven by the VM test, which had never run).
