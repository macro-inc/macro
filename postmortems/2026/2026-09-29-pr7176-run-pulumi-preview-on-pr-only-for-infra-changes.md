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
source: enriched
---

# fix(ci): run Pulumi Preview on PR only for infra changes

[#7176](https://github.com/macro-inc/macro/pull/7176), merged 2026-09-29.

## Symptom

Pulumi Preview ran on code-only pull requests and often became their slowest check.

## Root cause

After changed-file detection was repaired, the preview logic matched crate paths and shared Rust inputs. Changes such as a lockfile update could schedule all 32 stacks.

## Fix

Share an infra-specific trigger list between the workflow and detection script. Match individual stacks by infrastructure path, keep all-stack previews for shared infrastructure, and target only the Kafka stack for its topic registry.

## How it was found

The PR compared workflow durations and sampled jobs that rebuilt Lambda dependencies after changed-file detection was repaired.

## Prevention

Update `pulumi_preview_pr/test.rs` to exercise the real script for code-only, stack, topic, and shared-infrastructure changes.

## Prior art

- [#6823](https://github.com/macro-inc/macro/pull/6823): Repaired changed-file detection, exposing the overly broad preview rules.
