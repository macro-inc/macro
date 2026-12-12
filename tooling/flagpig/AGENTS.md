# flagpig

flagPig is the local stack's feature-flag server (bun + TypeScript, no
dependencies). Every local service and the web app read on/off flags from it
instead of PostHog. Design and user guide: the Feature flags section of
`docs/development/running-locally.md`.

## Scope

- Owns: HTTP API (`src/server.ts`), overrides (`src/store.ts`), declared
  flags (`src/declared.ts`), SDK `@experimental` surfacing (on `?detail=1`,
  `just flagpig list`/`get`), dashboard (`dashboard.html` plus its logic
  `src/palette.ts`, inlined by `src/dashboard.ts`, no build step),
  `just flagpig` (`src/cli.ts`; contract: `feature-flags` §7).
- Not here: the stack wiring (a host process, not a container) →
  `tooling/xtask/crates/xtask_local/src/local/flagpig.rs`; the frontend-only
  dev server's own flagPig → `apps/web/scripts/standalone-flagpig.ts`;
  clients → `crates/platform/config/feature_flags` (Rust), the web
  `FeatureFlagSource` and devtools (`flagpig-overrides.ts`).

## Checks

- `bun test tooling/flagpig`.
- Run it: `FLAGPIG_OVERRIDES=/tmp/flags.local PORT=8486 bun tooling/flagpig/src/main.ts`,
  then curl `/api/flags` and open `/`.

## Gotchas

- The HTTP API is a contract with the Rust and web clients: change paths or
  response shapes in all three at once.
- flagPig never talks to PostHog. A declared key missing in PostHog is
  caught by `checks/checks/python/posthog_feature_flags.py` (CI and the
  hourly `PostHog flag drift` run), not here. A new flag is
  created in PostHog by hand or the API (the `feature-flags` skill).
- It serves exactly `feature-flags.json`'s flags: an undeclared key is a 404.
- `FLAGPIG_ON`/`FLAGPIG_OFF` (comma-separated keys): unsaved startup overrides.
- The CLI's commands, exit codes and `--json` shapes are a contract with
  agents and the docs: change them with the skill and running-locally.
- Overrides persist only in the git-ignored `feature-flags.json.local`
  (`FLAGPIG_OVERRIDES`), written by `POST /api/overrides/save`; flips are
  in memory. A malformed file stops flagPig at start; on change (a stat
  poll) it is refused and the last overrides kept, else it replaces them.
  Undeclared keys there or in `FLAGPIG_ON/OFF` only warn (`Store.warning`).
- A plain bun process on the host (no container): one per stack instance,
  reached by containers on `host.docker.internal` (so it binds 0.0.0.0:
  the host-gateway address varies by Docker setup; see `src/main.ts`).
  Keep it dependency free: nothing installs packages for it.
- It reads `feature-flags.json` (`FLAGPIG_DECLARED`) once, at start.
- The dashboard uses only the HTTP API, by relative URL (served at `/` and
  at the proxy's `/flagpig/`); keep its logic in `src/palette.ts` (tested).
