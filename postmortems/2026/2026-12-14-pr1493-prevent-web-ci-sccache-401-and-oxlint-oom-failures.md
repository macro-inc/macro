---
pr: 1493
title: "fix(ci): prevent web CI sccache 401 and oxlint OOM failures"
date: 2026-12-14
area: "ci"
crates:
  - "xtask_workflows"
  - "web"
paths:
  - ".github/workflows/web-app-check-main.yml"
  - ".github/workflows/web-app-tests.yml"
  - "apps/web/scripts/agent-fold.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/test.rs"
severity: ci
source: written
---

# fix(ci): prevent web CI sccache 401 and oxlint OOM failures

[#1493](https://github.com/macro-inc/macro-internal/pull/1493).

## Symptom

Two failures broke `Web App Pr Checks` (`web-app-check-main.yml`) on pull requests:

1. `Web App / Test (changed files)` failed in `scripts/agent-fold.test.ts` when `just build-agent-fold-wasm` started `sccache` and received HTTP `401` from Namespace WebDAV (`nsws`).
2. `Web App / Typecheck` failed in `Check Floating Promises` (`oxlint --type-aware`) when Linux OOM-killed `tsgolint` with `SIGKILL`.

## Root cause

1. `Drop the remote cache token` wrote only `SCCACHE_WEBDAV_TOKEN=` to `$GITHUB_ENV`, leaving `SCCACHE_WEBDAV_ENDPOINT`, `SCCACHE_WEBDAV_KEY_PREFIX`, `SCCACHE_CONF`, and `RUSTC_WRAPPER` active (with `setup-nix-dev-shell`'s `$BASH_ENV` re-exporting `RUSTC_WRAPPER=.../sccache` on every bash invocation). Meanwhile `Test changed files` omitted `WASM_PKG_CACHE_DIR`, so when Vitest ran `scripts/agent-fold.test.ts` (for example after tripping `forceRerunTriggers`), `cached-wasm-build.sh` bypassed the local volume WASM cache and spawned `sccache` against WebDAV with an empty token. In addition, `sccache` treats an empty `SCCACHE_WEBDAV_ENDPOINT=` in `$GITHUB_ENV` as an invalid WebDAV config (`endpoint is empty`) rather than falling back to local cache.
2. `Web App / Typecheck` (`Run checks`) launched all 17 checks concurrently with `&` and no concurrency cap on a 16-vCPU / 32 GiB Mid runner. Running three full-`apps/web` Go typecheckers (`tsgo` for `type-check`, `tsgolint` for `oxlint --type-aware`, and `tsgo` for `type-check:functional`) simultaneously with 14 package typecheck and test commands pushed combined RSS past 32 GiB and triggered the OOM killer on `tsgolint`.

## Fix

1. Updated `drop_remote_cache_token` to clear `SCCACHE_WEBDAV_TOKEN`, `SCCACHE_WEBDAV_ENDPOINT`, `SCCACHE_WEBDAV_KEY_PREFIX`, `SCCACHE_CONF`, and `RUSTC_WRAPPER` in `$GITHUB_ENV`, append an `unset` for all five variables to `$BASH_ENV` so bash steps and nested `just` recipes keep them unset after `nix-dev-env` loads, stop `sccache` (with a `pkill -x sccache` backstop), and remove `$RUNNER_TEMP/sccache.toml`. Added `WASM_PKG_CACHE_DIR` (local volume cache only, without `WASM_PKG_HTTP_CACHE`) to `Test changed files` and `Test` so `scripts/agent-fold.test.ts` reuses the prebuilt WASM.
2. Split `Web App / Typecheck` into `HEAVY_TYPECHECKS` (`Check Types`, `Check Floating Promises`, `Check Functional Test Types`), run sequentially in one lane with `GOMEMLIMIT=16GiB`, and `PACKAGE_TYPECHECKS` (14 checks, `Check Teammate` first), bounded to 4 concurrent slots via a FIFO token pool.

## How it was found

Repeated PR CI failures in `Web App / Test (changed files)` (sccache HTTP 401 in `scripts/agent-fold.test.ts`) and `Web App / Typecheck` (`tsgolint` `SIGKILL` across multiple PR runs).

## Prevention

Extended `xtask_workflows` unit tests (`changed_tests_restore_wasm_from_the_http_cache_without_exposing_the_token`, `typecheck_runs_its_checks_together_and_fails_on_any`, `every_former_typecheck_step_still_runs`) to execute the generated `drop_remote_cache_token` script against mock `$GITHUB_ENV` and Nix `$BASH_ENV`, assert `WASM_PKG_CACHE_DIR` without `WASM_PKG_HTTP_CACHE` on `Test changed files`, and assert sequential heavy execution with `GOMEMLIMIT=16GiB` and bounded parallel execution.

## Prior art

- [#260](https://github.com/macro-inc/macro-internal/pull/260) `postmortems/2026/2026-12-08-pr260-run-the-web-changed-files-tests-on-the-shared-web-ci-volume.md`: added `configure_namespace_sccache` and `drop_remote_cache_token` to `test_changed`, leaving `SCCACHE_WEBDAV_ENDPOINT` set and `WASM_PKG_CACHE_DIR` unset on `run_changed_tests`.
- [#9784](https://github.com/macro-inc/macro/pull/9784) `postmortems/2026/2026-11-05-pr9784-give-sccache-a-minute-to-start-against-a-slow.md`: starting a new sccache server probes WebDAV immediately, failing with 401 whenever `SCCACHE_WEBDAV_ENDPOINT` stays set without valid auth.
- [#5005](https://github.com/macro-inc/macro/pull/5005) `postmortems/2026/2026-07-18-pr5005-mask-the-namespace-sccache-token-in-workflow-logs.md`: `configure_namespace_sccache` exports every `nsc cache sccache setup` key into `$GITHUB_ENV`, so disabling remote sccache must clear all WebDAV keys.
- [#7338](https://github.com/macro-inc/macro/pull/7338) `postmortems/2026/2026-10-01-pr7338-keep-bash-env-from-restoring-ld-library-path-in.md`: `$BASH_ENV` re-sources Nix dev-shell variables in nested bash scripts, restoring `RUSTC_WRAPPER` unless cleared in `$BASH_ENV` as well.
- [#9949](https://github.com/macro-inc/macro/pull/9949): introduced unbounded parallel `typecheck_in_parallel()` when `TYPECHECKS` had 9 checks, before later additions grew it to 17 simultaneous processes.
- [#2177](https://github.com/macro-inc/macro/pull/2177) `postmortems/2026/2026-03-25-pr2177-max-concurrent-typegen.md`: unbounded concurrent CI type-generation processes exhausted runner memory until concurrency was capped.
- [#1465](https://github.com/macro-inc/macro-internal/pull/1465): sized `apps/web` `type-check` alone at 16 GiB, showing multiple concurrent web typecheckers exceed a 32 GiB runner.
- [#14310](https://github.com/macro-inc/macro/pull/14310): hit the same 32 GiB Mid runner memory limit in `web_app_check_main.rs` (`run_changed_tests`).
