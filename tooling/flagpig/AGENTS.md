# flagpig

flagPig is the local stack's feature-flag server (bun + TypeScript, no
dependencies). Every local service and the web app read on/off flags from it
instead of PostHog. Design and user guide: the Feature flags section of
`docs/development/running-locally.md`.

## Scope

- Owns: HTTP API (`src/server.ts`), persisted state (`src/store.ts`),
  declared flags (`src/declared.ts`, root `feature-flags.json`), SDK
  `@experimental` surfacing (reads `packages/sdk/scripts/experimental-flags.ts`,
  shown on `?detail=1`, dashboard, and `just flagpig list`/`get`), dashboard
  (`dashboard.html`, no build step), and `just flagpig` (`src/cli.ts`; contract
  in `feature-flags` skill §7).
- Not here: the stack wiring (a host process, not a container) →
  `tooling/xtask/crates/xtask_local/src/local/flagpig.rs`; the frontend-only
  dev server's own flagPig → `apps/web/scripts/standalone-flagpig.ts`;
  clients → `crates/platform/config/feature_flags` (Rust) and the web
  `FeatureFlagSource`.

## Checks

- `bun test tooling/flagpig`.
- Run it: `FLAGPIG_STATE=/tmp/flagpig.json PORT=8486 bun tooling/flagpig/src/main.ts`,
  then curl `/api/flags` and open `/`.

## Gotchas

- The HTTP API is a contract with the Rust and web clients: change paths or
  response shapes in all three at once.
- flagPig never talks to PostHog. Drift between PostHog and
  `feature-flags.json` is caught by `checks/checks/python/posthog_feature_flags.py`
  (CI and the hourly `PostHog flag drift` run), not here. A new flag is
  created in PostHog by hand or the API (the `feature-flags` skill).
- flagPig serves exactly the flags in `feature-flags.json`: an undeclared
  key is a 404 (and a CLI error); there is no way to add one but the file.
- `FLAGPIG_ON` / `FLAGPIG_OFF` (comma-separated declared keys) set flags as
  local values on every start. An undeclared key there stops flagPig.
- The CLI's commands, exit codes and `--json` shapes are a contract with
  agents and the docs: change them with the skill and running-locally.
- A local edit (dashboard/CLI) beats the declared local value; only edits are
  persisted.
- A plain bun process on the host (no container): one per stack instance,
  reached by containers on `host.docker.internal` (so it binds 0.0.0.0:
  the host-gateway address varies by Docker setup; see `src/main.ts`).
  Keep it dependency free: nothing installs packages for it.
- It reads `feature-flags.json` (`FLAGPIG_DECLARED`) once, at start.
- The dashboard uses relative URLs; it is served at `/` and behind the
  stack proxy at `/flagpig/`.
