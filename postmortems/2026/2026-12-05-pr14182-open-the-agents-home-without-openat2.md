---
pr: 14182
title: "fix(teammates_admin): open the agent's home without openat2, which the guest unit refuses"
date: 2026-12-05
area: "teammates_admin"
crates:
  - "teammates_admin"
paths:
  - "tooling/teammates_admin/src/guest/agent_home.rs"
  - "tooling/teammates_admin/src/guest/agent_home/test.rs"
  - "tooling/teammates_admin/Cargo.toml"
  - "docs/design/teammates-control-plane.md"
severity: user-facing
source: written
---

## Symptom

On an agent computer running the guest daemon, every command that touches the
agent's home answered `failed`: `screen.take` (so a person's take-over of the
agent's screen was refused), `clipboard.check` and `home.rebuild`. The daemon
logged `Function not implemented (os error 38)`. Unit tests passed.

## Root cause

The daemon opened paths below the agent's home with `openat2`
(`RESOLVE_NO_SYMLINKS | RESOLVE_BENEATH`). Its systemd unit sets
`RestrictSUIDSGID=true`; systemd's seccomp filter can't inspect `openat2`'s
flags (they live in a struct), so it refuses the call with `ENOSYS`. Unit
tests run without the unit's seccomp filters, and the NixOS VM test that runs
the real unit was built but not run (no KVM where the change was made, and no
CI job runs it).

## Fix

`open_beneath` walks the path one `openat(O_DIRECTORY | O_NOFOLLOW)` per
component from the home's descriptor and refuses any component that is not a
plain name (`..`, `/`), which keeps the same guarantee: no symlink is
followed and nothing above the home is reached. The unit's hardening is
unchanged.

## How it was found

The dev proof of the step's commands: a forced `switch-failed` status made the
harness send `home.rebuild`, and the daemon's journal showed `ENOSYS`.
`systemd-run -p RestrictSUIDSGID=yes` on the computer confirmed `openat2`
fails there and succeeds without it.

## Prevention

`every_command_works_where_the_unit_refuses_openat2` installs a seccomp filter
that refuses `openat2` with `ENOSYS` on the test's thread and runs take,
release, the clipboard check and a rebuild (red before the fix). Another test
covers a symlink in the middle of a path; `agent_home.rs`'s module doc names
the unit's rule. A CI job that runs the macro-box VM tests
with KVM is a separate follow-up.

## Prior art

None found: no postmortem or commit covers systemd sandboxing or seccomp
breaking a macro-box unit.
