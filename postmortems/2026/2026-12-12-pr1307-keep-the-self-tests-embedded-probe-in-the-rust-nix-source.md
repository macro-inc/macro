---
pr: 1307
title: "fix(code-execution): keep the self-test's embedded probe in the Rust Nix source"
date: 2026-12-12
area: "code-execution"
crates:
  - "code_execution_service"
paths:
  - "nix/cloud-storage.nix"
severity: ci
source: written
---

# fix(code-execution): keep the self-test's embedded probe in the Rust Nix source

[#1307](https://github.com/macro-inc/macro-internal/pull/1307).

## Symptom

Every Deploy on Push run since #725 failed in "Build code-execution-service
binaries": `couldn't read services/code_execution_service/src/self_test/probe.ts:
No such file or directory`. A failed binary build skips migrations, every
service, the sync and MCP workers, and the web app, so none of those shipped to
Dev.

## Root cause

`code_execution_service` embeds the escape probe its startup self-test runs with
`include_str!`, but the Rust source filter in `nix/cloud-storage.nix` keeps
`.ts` files only in a few listed directories, so `cleanSourceWith` pruned the probe
before the build.

## Fix

A narrow `selfTestProbeFilter` keeps `.ts` files in that one directory, like
`routineCatalogFilter` does for the routine catalog; matching every `.ts` would
pull the web app into the Rust source hash.

## How it was found

The failed deploy runs' build logs.

## Prevention

None added. PR CI compiles with plain Cargo, and `check deploy nix sources`
compares only a fixed list of embedded files, so a new embedded file type still
fails first in a deploy. A check that every `include_str!` and `include_bytes!`
path in a deploy's crates exists in its pruned source would catch the class.

## Prior art

- #465 keep `artifacts_core`'s embedded `.js` assets in the Rust Nix source.
- #9886 / #10137 keep routine programs in the Rust build.
- #11656 keep the rate limiter's Lua script in Rust deploy sources.
- #9950 keep Rust template stylesheets in the build source.
- #8963 keep proto files in service build sources.
- #7451 keep the pptx engine's fonts and shape definitions in the Nix source.
- #5787 embed `ensure_ready.sh` in Nix deploy sources.
