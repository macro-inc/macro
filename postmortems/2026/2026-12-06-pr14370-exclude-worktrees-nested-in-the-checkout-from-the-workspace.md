---
pr: 14370
title: "fix(cargo): exclude worktrees nested in the checkout from the workspace"
date: 2026-12-06
area: "cargo"
crates:
  - "workspace"
paths:
  - "Cargo.toml"
severity: internal
source: written
---

# fix(cargo): exclude worktrees nested in the checkout from the workspace

[#14370](https://github.com/macro-inc/macro/pull/14370), merged 2026-12-06.

## Symptom

In a git worktree made inside the checkout (`.worktrees/<name>` or
`.claude/worktrees/<name>`), `cargo fmt --all -- --check` printed cargo-fmt's
help text and exited 1 without formatting or checking anything, which reads
like a formatting failure.

## Root cause

The nested worktree's `vendor/sqlx-postgres` is not under its own workspace's
members, so cargo searches upward for a workspace root and stops at the outer
checkout's `Cargo.toml`. That manifest neither lists nor excludes the nested
path, so cargo errors that the package believes it is in a workspace when it
is not, and `cargo fmt --all` reports the failure by printing its usage.

## Fix

Add `.worktrees` and `.claude/worktrees` to the root workspace's `exclude`
list, so cargo treats crates under a nested worktree as outside the outer
workspace and resolves them against the worktree's own manifest.

## How it was found

Agents running `cargo fmt --all -- --check` in nested worktrees saw the help
text instead of a format report.

## Prevention

None added: the exclude list covers the two places tooling creates nested
worktrees, and the comment beside it says why they are there.

## Prior art

None found (searched `postmortems/` and the git history of `Cargo.toml`).
