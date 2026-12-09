---
pr: 6823
title: "fix(ci): make Pulumi Preview on PR see the changed files"
date: 2026-09-23
area: "ci"
crates: []
paths:
  - ".github/scripts/detect-affected-services.sh"
  - ".github/workflows/pulumi_preview_pr.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/pulumi_preview_pr.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/pulumi_preview_pr/test.rs"
severity: ci
source: enriched
---

# fix(ci): make Pulumi Preview on PR see the changed files

[#6823](https://github.com/macro-inc/macro/pull/6823), merged 2026-09-23.

## Symptom

Pulumi Preview on PR passed without running previews, including on Rust changes and stack-only infrastructure changes.

## Root cause

The changed-files action wrote a space-separated list without a trailing newline. The workflow's `while read` loops did not consume that unterminated line, so no paths matched services.

## Fix

`.github/workflows/pulumi_preview_pr.yml` and its generator read the JSON changed-file array and turn it into one path per line. The detection loops use that file, and the workflow warns for unmapped stack paths.

## How it was found

Preview runs showed a green status without previews and logged that no services were affected.

## Prevention

`tooling/xtask/crates/xtask_workflows/src/workflows/pulumi_preview_pr/test.rs` checks JSON output configuration and that the three matching loops read the extracted paths.

## Prior art

- [#4736](https://github.com/macro-inc/macro/pull/4736): The restructuring after which the workflow stopped previewing changes.
