---
pr: 9895
title: "fix(local): keep each local stack signed in independently"
date: 2026-11-09
area: "local"
crates:
  - "web"
paths:
  - ".agents/skills/local-preview/SKILL.md"
  - "Cargo.lock"
  - "apps/web/src/features/auth/useSsoLogin.test.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/lib/core/constant/servers.test.ts"
  - "apps/web/src/lib/core/constant/servers.ts"
  - "apps/web/src/vite-env.d.ts"
  - "docs/agent-guide/login.md"
  - "docs/development/running-locally.md"
  - "tooling/seed_cli/README.md"
  - "tooling/seed_cli/justfile"
  - "tooling/seed_cli/src/config.rs"
  - "tooling/seed_cli/src/entity/scenario/apply.rs"
  - "tooling/xtask/crates/xtask_local/Cargo.toml"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend/bundle_cache/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/proxy.rs"
  - "tooling/xtask/crates/xtask_local/src/local/proxy/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/seed_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/seed_env/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/stack.rs"
  - "tooling/xtask/crates/xtask_local/src/local/stack/test.rs"
severity: user-facing
source: backfilled
---

# fix(local): keep each local stack signed in independently

[#9895](https://github.com/macro-inc/macro/pull/9895), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

Browsers scope cookies by host and ignore the port, so every local stack
on one machine (`just run_local`, `just stack up`) shared one cookie jar
on `localhost`, the machine hostname or a tailnet name. Signing in to one
stack replaced the other's session cookies. Because local stacks share a
signing secret, the other stack then accepted the foreign token and
answered as a user it doesn't have (500s), or signed the user out.

## Fix

Each instance's Caddy proxy namespaces the cookies it carries. Services
and their cookie names don't change.

```
service  Set-Cookie: local-macro-access-token=…
proxy a  Set-Cookie: macro-a--local-macro-access-token=…        (after any __Host- / __Secure-)

browser  Cookie: macro-a--local-macro-access-token=…; macro-b--…; local-macro-…; login=true
proxy a  Cookie: local-macro-access-token=…                     (only stack a's cookies,
                                                                 prefix stripped; everything
                                                                 else stays in the browser)
```

Only local mode does this. `run_dev` keeps hosted-style cookies, and
production code paths are untouched.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/useSsoLogin.test.ts`
- `apps/web/src/lib/core/constant/servers.test.ts`

## Prior art

_not recorded_
