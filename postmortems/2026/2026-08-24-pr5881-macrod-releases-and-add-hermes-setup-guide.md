---
pr: 5881
title: "Fix macrod releases and add Hermes setup guide"
date: 2026-08-24
area: "unknown"
crates:
  - "docs"
  - "web"
paths:
  - ".github/actions/setup-nix-dev-shell/action.yml"
  - ".github/workflows/build_agent_daemon_on_tag.yml"
  - "apps/docs/AI/bring-your-own.mdx"
  - "apps/docs/docs.json"
  - "apps/web/src/features/channel/Bots/BotAgentSection.tsx"
  - "nix/cloud-storage.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_agent_daemon_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_agent_daemon_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps/test.rs"
severity: user-facing
source: enriched
---

# Fix macrod releases and add Hermes setup guide

[#5881](https://github.com/macro-inc/macro/pull/5881), merged 2026-08-24.

## Symptom

A failed platform build could prevent successful agent daemon artifacts from being published.

## Root cause

The release workflow tied publishing to the platform build matrix's overall success.

## Fix

`build_agent_daemon_on_tag.yml` publishes artifacts from successful builds and uses the Linux build cache. The Linux build selects a minimal Nix shell, and the bot setup UI links to the new self-hosting guide.

## How it was found

_not recorded_

## Prevention

Workflow tests under `tooling/xtask/crates/xtask_workflows/src/workflows` cover agent daemon publishing and shell setup.

## Prior art

None found.
