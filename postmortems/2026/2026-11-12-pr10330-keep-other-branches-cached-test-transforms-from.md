---
pr: 10330
title: "fix(web): keep other branches' cached test transforms from failing tests"
date: 2026-11-12
area: "web"
crates:
  - "ai-editing-worker"
  - "code-mode-sdk"
  - "collaboration"
  - "email-renderer"
  - "graphics"
  - "loro-mirror"
  - "machine"
  - "marketing"
  - "mcp-chatgpt-worker"
  - "observability"
  - "sdk-docs"
  - "sdk-mcp"
  - "spreadsheet"
  - "web"
paths:
  - "apps/marketing/package.json"
  - "apps/web/package.json"
  - "apps/web/vitest.config.ts"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "packages/code-mode-sdk/package.json"
  - "packages/collaboration/package.json"
  - "packages/email-renderer/package.json"
  - "packages/graphics/package.json"
  - "packages/loro-mirror/package.json"
  - "packages/machine/package.json"
  - "packages/observability/package.json"
  - "packages/sdk-docs/package.json"
  - "packages/sdk-mcp/package.json"
  - "packages/spreadsheet/package.json"
  - "services/ai-editing-worker/package.json"
  - "services/mcp-chatgpt-worker/package.json"
severity: user-facing
source: enriched
---

# fix(web): keep other branches' cached test transforms from failing tests

[#10330](https://github.com/macro-inc/macro/pull/10330), merged 2026-11-12.

## Symptom

Unrelated branches could fail web CI with missing generated schema imports or stale module resolution.

## Root cause

The shared Vitest filesystem cache keyed transforms by source and path, although typed `import.meta.glob` expansion and resolved imports can change with other files.

## Fix

The workspace upgrades Vitest to 5.1.0. The CI cache key includes lockfile and web TypeScript configuration changes, and `apps/web/vitest.config.ts` documents the dependency on the shared-cache behavior.

## How it was found

Multiple CI runs failed because a cached notification coverage transform imported a generated file missing on that branch.

## Prevention

No new regression test added.

## Prior art

None found.
