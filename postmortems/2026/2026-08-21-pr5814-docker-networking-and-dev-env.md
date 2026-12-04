---
pr: 5814
title: "fix(cursor-cloud):  docker networking, and dev env"
date: 2026-08-21
area: "cursor-cloud"
crates:
  - "web"
paths:
  - ".cursor/cloud-lib.sh"
  - ".cursor/infra.sh"
  - ".cursor/stack.sh"
  - "apps/web/scripts/keep-import-meta-dev.test.ts"
  - "apps/web/scripts/keep-import-meta-dev.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/vite.base.ts"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
severity: user-facing
source: enriched
---

# fix(cursor-cloud):  docker networking, and dev env

[#5814](https://github.com/macro-inc/macro/pull/5814), merged 2026-08-21.

## Symptom

On a cloud development stack, services timed out connecting to Postgres across Docker bridges. Static local-stack builds also showed the passwordless code form instead of auto-submitting the local code.

## Root cause

The VM lacked the required legacy iptables support for custom bridge forwarding. Vite derived `import.meta.env.DEV` from production `NODE_ENV` despite development mode.

## Fix

The cloud scripts install legacy iptables and reapply bridge forwarding once networks exist. `vite.base.ts` preserves the development flag for development-mode builds with a local backend origin.

## How it was found

Both symptoms were observed during a cloud development stack startup.

## Prevention

`apps/web/scripts/keep-import-meta-dev.test.ts` checks when the build flag override applies.

## Prior art

None found.
