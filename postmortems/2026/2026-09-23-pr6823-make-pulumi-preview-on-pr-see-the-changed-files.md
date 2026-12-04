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
source: backfilled
---

# fix(ci): make Pulumi Preview on PR see the changed files

[#6823](https://github.com/macro-inc/macro/pull/6823), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

`Detect Changed Services` reads the changed-file list from `.github/outputs/all_changed_files.txt` with `while IFS= read -r file`. tj-actions/changed-files writes that file joined by its default space separator, with no trailing newline. `read` returns non-zero on an unterminated final line, so none of the three loops ever ran. Every service stayed unmatched, including the `stack_path` matching for `infra/stacks/<svc>/**` and the global rule for `infra/packages/**`, even though both mappings were already in the script.

## Fix

- The changed-files step now writes JSON (`json: true`, `escape_json: false`, the same setup `assign_labels` already uses). The detect step splits `all_modified_files.json` into one path per line with `jq -r '.[]'`, and all three loops read that file. That output includes deleted files, which `all_changed_files` leaves out, so a PR that only deletes stack files still gets a preview. This also handles paths with spaces, which the repo has.
- After matching, the step emits a `::warning::` for any changed `infra/stacks/<dir>` that no service's `stack_path` claims (for example `gateway`, `macrodb`, `web-app`, `doppler-projects`). Those stacks are not in `.github/services-config.json`, so the reusable preview workflow cannot preview them. The warning shows the gap instead of passing silently.
- Changes are made in the generator (`tooling/xtask/crates/xtask_workflows/src/workflows/pulumi_preview_pr.rs`), and `pulumi_preview_pr.yml` is regenerated. A unit test checks that the detect step no longer reads the `.txt` output and that the step asks for unescaped JSON.
- `.github/scripts/detect-affected-services.sh` is deleted. No workflow has called it since #3578 moved dev deploys to deploy-everything-on-push, and it repeated the workflow's logic with a looser prefix match (`infra/stacks/document-storage` also matched `document-storage-bucket-integrations`).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
