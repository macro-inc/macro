---
pr: 260
title: "fix(ci): run the web changed-files tests on the shared web-ci volume"
date: 2026-12-08
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/actionlint.yaml"
  - ".github/workflows/web-app-check-main.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/vars.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/test.rs"
severity: ci
source: written
---

# fix(ci): run the web changed-files tests on the shared web-ci volume

[#260](https://github.com/macro-inc/macro-internal/pull/260), moved from
[macro-inc/macro#14686](https://github.com/macro-inc/macro/pull/14686).

## Symptom

PR CI's `Web App / Test (changed files)` started from an empty cache volume on
52 of 241 runs (`Some cache paths missing: … /nix …`, `1.4M have been used`):
no Nix store, `node_modules`, wasm packages or Vitest module cache. Those runs
took 15.5 minutes on average against 8.6 on a warm volume.

## Root cause

[macro-inc/macro#14310](https://github.com/macro-inc/macro/pull/14310) gave the
job a Namespace cache tag of its own (`web-ci-vitest`), so it
was the tag's only writer, once per run. Namespace keeps a tag's volume on the
nodes that ran its jobs, and a job placed on a node with no copy starts empty.
In the same runs, the shared `web-ci` tag started empty for about 2% of
Typecheck (same profile) and Biome jobs, the single-job `web-codegen` tag for 8%,
and `web-ci-vitest` for 12–22%. The split was made to keep Typecheck and Biome
from queueing behind the job, but the runner profile picks machines, and that
profile was already shared.

## Fix

The job runs on `web-ci`. On a rare empty volume it restores `/nix` from the Nix
seed and both wasm packages from the HTTP cache, as the other web PR checks do,
and the Vitest step runs without the remote cache's token: it is cleared from
the job environment, and the sccache server a wasm build started, which keeps
it in memory, is stopped.

## How it was found

Comparing the cache action's log lines and step durations across every run of
the job in one evening's PR CI, against the other web jobs in the same runs.

## Prevention

`web_checks_share_the_web_ci_volume` pins each web check's cache tag and fails
on a new job until its tag is chosen. The `web-ci` doc comment says when a job
may have a tag of its own.

## Prior art

- [macro-inc/macro#9858](https://github.com/macro-inc/macro/pull/9858): empty volumes hit about 7% of jobs; added the Nix seed for them.
- [macro-inc/macro#9949](https://github.com/macro-inc/macro/pull/9949): added the wasm package HTTP cache as the fallback for a volume miss.
- [macro-inc/macro#4295](https://github.com/macro-inc/macro/pull/4295): branch-scoped cache tags left new branches cold; fixed with one shared tag.
- [macro-inc/macro#14310](https://github.com/macro-inc/macro/pull/14310): introduced the dedicated `web-ci-vitest` tag this reverts.
- [macro-inc/macro#14311](https://github.com/macro-inc/macro/pull/14311): a failed job commits nothing to its volume; Main Tests saves its module cache to the Actions cache.
- [macro-inc/macro#14263](https://github.com/macro-inc/macro/pull/14263): the module cache went cold on lockfile changes (a key problem, not a volume one).
