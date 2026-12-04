---
pr: 7176
title: "fix(ci): run Pulumi Preview on PR only for infra changes"
date: 2026-09-29
area: "ci"
crates: []
paths:
  - ".github/workflows/pulumi_preview_pr.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/pulumi_preview_pr.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/pulumi_preview_pr/test.rs"
severity: ci
source: backfilled
---

# fix(ci): run Pulumi Preview on PR only for infra changes

[#7176](https://github.com/macro-inc/macro/pull/7176), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

Since #6823 fixed change detection (Sep 23), `Pulumi Preview on PR` has been the slowest check on most Rust PRs. Its p50 went from about 0.8 min to about 17 min, and the time until all checks finish on those PRs went from about 10 min to about 18.

Before #6823, detection matched nothing on every PR, so the workflow did no work. Once it worked, it previewed far too much:

- Any change to `Cargo.lock`, `Cargo.toml`, `.sqlx/*`, `nix-support/*`, or `.github/workspace-dep-closures.json` previewed **all 32 stacks**. In a sample of 40 runs since #6823, most did exactly that (e.g. #7131 and #7132, which matched only on `Cargo.lock`).
- Each stack that deploys Lambdas rebuilds them from scratch before previewing. PR jobs have no S3 Nix cache, and cargo recompiles third-party crates such as sqlx, rdkafka, and aws-lc-sys. In a sampled `document-storage-service` job, that build took 12.3 of the job's 15 minutes.

The plan for a code-only change is always the same and tells you nothing:

```
~  aws:lambda:Function document-upload-finalizer-lambda-dev update [diff: ~code,lastModified]
~  docker-build:index:Image latest update [diff: ~contextHash,dockerfile]
+- aws:ecs:TaskDefinition cloud-storage-service replace
```

## Fix

- **Triggers:** `infra/**`, `.github/kafka-cluster-topics.json`, `.github/services-config.json`, and the preview's own workflow, actions, and scripts. One `TRIGGER_PATHS` const now feeds both the workflow trigger and the changed-files filter.
- **Detection:**
  - A change under `infra/stacks/<x>/**` previews the service whose `stack_path` matches.
  - `infra/packages/*`, root `infra/*` files (e.g. `bun.lock`), and the preview machinery preview every stack.
  - `.github/kafka-cluster-topics.json` previews `kafka-cluster`. That stack reads its topics from this file, which is the only stack input outside `infra/`.
- **Removed:** matching on `source_paths` and on the crate dependency closures. `workspace-dep-closures.json` stays, because nix and the dependency check still use it.

## How it was found

_not recorded_

## Prevention

- The detection tests now run the real script against a table of changed-file sets: code, lockfile, and `.sqlx` changes preview nothing; a stack edit previews only that stack; the Kafka topics file previews only `kafka-cluster`; shared infra previews every stack. The bootstrap-deferral test uses the same helper.
- `cargo test -p xtask_workflows` (39 passed), `just check`, and `cargo x workflows` regeneration (only `pulumi_preview_pr.yml` changes).
- Replayed the new detection against the real `services-config.json` using the changed files of 9 recent PRs (#6429, #6873, #6948, #7022, #7031, #7068, #7131, #7132, #7144). All now preview nothing. Before this change, several of them previewed all 32 stacks.
- The workflow itself hasn't run on GitHub yet. This PR touches none of its trigger paths except the workflow file, which previews every stack, so its own run will exercise the "all stacks" path.

## Prior art

_not recorded_
