---
pr: 700
title: "fix(tooling): build mj on macOS so the dev shell and iOS releases work"
date: 2026-12-10
area: "tooling"
crates:
  - "mj"
paths:
  - "postmortems/2026/2026-12-10-pr700-build-mj-on-macos-so-the-dev-shell-and-ios-releases-work.md"
  - "tooling/mj/src/outbound/process.rs"
  - "tooling/mj/tests/mj.rs"
severity: internal
source: written
---

# fix(tooling): build mj on macOS so the dev shell and iOS releases work

[#700](https://github.com/macro-inc/macro-internal/pull/700).

## Symptom

`nix develop` failed on macOS with "cannot find value `SI_USER` in crate
`libc`" while building mj. Every iOS App Store release run sets up the dev
shell on a macOS runner, so each one stopped at its first Nix step.

## Root cause

mj's signal handler compared `si_code` with `libc::SI_USER` to tell a
terminal's Ctrl-C from a `kill`. The libc crate defines `SI_USER` only for
Linux and a few other targets, not Apple ones. mj's tests and its Nix check
run only on Linux, so nothing compiled it for macOS before it merged. The idea
doesn't carry over either: macOS sets `si_code` to 0 for both a terminal's
Ctrl-C and `kill`, so the SDK's `SI_USER` value (0x10001) would never match.

## Fix

Linux keeps the `si_code` check. Elsewhere mj opens `/dev/tty` once at start
and, on a SIGINT or SIGQUIT, asks whether its process group is that terminal's
foreground group. The terminal signals that whole group, so the command
already has the Ctrl-C and mj forwards nothing; otherwise, or with no
controlling terminal, it forwards the signal. A new test sends
SIGINT to mj by pid from outside the terminal's foreground and expects the
command to get it.

## How it was found

An iOS release run failed before building, and its log showed the compile
error. A small C program on macOS then showed `si_code` is 0 for both kinds of
SIGINT.

## Prevention

The new test fails on macOS if mj stops forwarding a SIGINT sent by pid,
which is what an `SI_USER` constant swap would do. A compile error on macOS
still shows up only in a macOS build: the dev shell and iOS releases. PR CI
has no macOS job for mj.

## Prior art

None found.
