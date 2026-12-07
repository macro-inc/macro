---
pr: 14397
title: "fix(macrod): keep the pre-move installer commands working"
date: 2026-12-06
area: macrod
crates:
  - macrod
paths:
  - "crates/coding_agent_worker/install/install.sh"
  - "crates/coding_agent_worker/install/install.ps1"
severity: user-facing
source: written
---

## Symptom

The published one-line macrod install commands (`curl -fsSL .../crates/coding_agent_worker/install/install.sh | sh` and the `irm ... | iex` PowerShell one) answered 404.

## Root cause

The repository-wide crate reorg (#10111) moved macrod to `crates/ai/teammates/macrod`, and its installers with it. The installer's address is a raw GitHub path into the repository, so moving the file changed a public URL. It had been published in the bring-your-own docs page and in the Macro agent's built-in setup steps, which deployed services keep serving until they redeploy.

## Fix

Forwarding installers at the old path fetch and run the moved ones, passing options through.

## How it was found

Reviewing macrod after the reorg: the installers' own usage comments had changed path.

## Prevention

A stable install URL that does not name a repository path is proposed separately, so a later move cannot change what users run.

## Prior art

None found: no earlier fix covers a published URL broken by moving files. The commands were introduced in #8448.
