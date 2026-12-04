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
source: backfilled
---

# fix(cursor-cloud):  docker networking, and dev env

[#5814](https://github.com/macro-inc/macro/pull/5814), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two local-stack issues that showed up on a Cursor Cloud `stack up`:

1. **Docker inter-container networking.** The Cloud VM image does not ship `iptables`. Dockerd programs the *legacy* FORWARD table, but with the binary missing it only wires `docker0`. Compose services live on custom `br-*` bridges, so auth/storage/etc. timed out connecting to Postgres (`pool timed out while waiting for an open connection`). Host-published ports kept working, which is why `/app/` loaded while `/auth/health` never did.

   `.cursor/cloud-lib.sh` now installs `iptables-legacy` before starting dockerd (instead of silently skipping) and adds missing `DOCKER-FORWARD` ACCEPT rules for every Docker bridge. `infra.sh` / `stack.sh` re-apply those rules after networks exist.

2. **Passwordless auto-login on `stack up`.** `just run_local` uses the Vite **dev server**, so `import.meta.env.DEV` is true and the UI auto-submits the one-time code the local auth service returns (`return_passwordless_code`). `just stack up` served a `vite build` with `MODE=development` and `NODE_ENV=production`. Vite compiles `import.meta.env.DEV` from `NODE_ENV`, not `MODE`, so the static bundle dropped that path and showed the OTP form.

   Local-backend static builds already set `VITE_LOCAL_BACKEND_ORIGIN` (`stack up` and Fly preview). `apps/web/vite.base.ts` now keeps `import.meta.env.DEV` true for those builds via Vite's user `define` (so `NODE_ENV` stays `production` and Solid stays on prod exports). Hosted `just build-dev` does not set the origin, so DEV stays false. Login source is unchanged.

## How it was found

_not recorded_

## Prevention

- [x] Reproduced: container→Postgres ICC timed out; host→Postgres worked; `/auth/health` 502 until FORWARD rules were added.
- [x] Confirmed the served stack bundle inlined `DEV:!1` and compiled out the auto-code path (`return!0` after passwordless).
- [x] Auth passwordless API returns `{"code":"..."}` with the local `return_passwordless_code` binary.
- [x] `keepImportMetaDev` unit tests: stack/preview origin keeps DEV; `build-dev` (no origin) does not; serve does not override; production MODE throws.
- [ ] Fresh `just stack up` (no `--frontend-dist`) should produce a bundle where `import.meta.env.DEV` is true; email login should skip the OTP form, same as `just run_local`.
- [ ] Fresh Cloud bake / `bash .cursor/stack.sh` should reach `cursor-cloud stack: app ready` without a `/auth/health` timeout.
- [ ] `just build-dev` still compiles `import.meta.env.DEV` to false. Fly preview (`VITE_LOCAL_BACKEND_ORIGIN=same-origin`) keeps DEV true.


<div><a href="https://cursor.com/agents/bc-9cb7cbec-73e3-47cc-a847-6dc9da6ccd6d?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9cb7cbec-73e3-47cc-a847-6dc9da6ccd6d&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
