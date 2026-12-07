---
name: pattern-cloudflare-worker
description: "How Cloudflare Workers are built here — TypeScript workers under services/ with wrangler config per environment, Zod-parsed bindings, the @macro-inc/observability worker instrumentation, secrets, and deploy workflows. Load before adding or changing a Cloudflare Worker, its wrangler.toml/jsonc, bindings, vars, or secrets."
---

# Cloudflare Worker pattern

Workers live in `services/<name>/` (`ai-editing-worker`, `mcp-chatgpt-worker`,
`cla-worker`, `analytics-proxy`, `sync-service`, and the bots under
`services/bots_service/`) and in `packages/sdk-docs`. They deploy with `wrangler`, not
Pulumi, and none of the Rust, ECS, or Doppler steps apply.

## Role model

`services/mcp_chatgpt_service`, the smallest complete worker:

- `src/worker.ts`: the default export is
  `instrument({ fetch }, env => createWorkerTraceConfig({…}))` from
  `@macro-inc/observability/worker`: a root span per request, `traceparent`
  propagation, spans flushed after the response. The handler is built once per
  isolate from parsed config.
- `src/config.ts`: a `Bindings` type and a Zod schema; `parseConfig(env)` fails
  loudly on a missing or malformed value.
- `wrangler.jsonc`: `vars` per environment.
- `.github/workflows/deploy_mcp_chatgpt_worker.yml`: the deploy workflow, per
  environment.

`services/ai_editing_service` shows a larger one: hono routes in
`src/endpoints/`, D1 and Browser bindings, model calls under the `Telemetry`
facade. `services/cla_service` is the model the
[new service guide](../../../docs/guides/new-service.md) points at.

## How we do it

- **Config.** Non-secret values go in every `[env.*.vars]` block (named
  environments don't inherit top-level `vars`), and in `wrangler.docker.toml`
  for a worker that runs in the local stack. Secrets are `wrangler secret put
  --env <env>`, typed in the bindings and listed in the worker's `AGENTS.md`.
  Hosts of Macro services come from the same tables as everywhere else
  ([config rule](../../rules/config-and-service-urls.md)).
- **Telemetry.** Only the `@macro-inc/observability` facade, never OpenTelemetry
  imports (ast-grep `ts/tsx-observability-facade`). Pass a parent span
  explicitly to work that continues after the request handler returns
  ([observability rule](../../rules/observability.md)).
- **Auth.** A worker that acts for a user runs the SDK or service calls with the
  caller's token, so the backend's checks apply; internal calls use a scoped
  shared secret held as a worker secret.

## Gotchas

- Agents never deploy: no `wrangler deploy`, `wrangler secret put`, or deploy
  workflow dispatch without an explicit request.
  `bunx wrangler deploy --dry-run --env dev --outdir <dir>` bundles without
  deploying.
- A worker calling another hostname in the same Cloudflare zone needs the
  `global_fetch_strictly_public` compatibility flag (see `ai-editing-worker`'s
  `wrangler.toml`).
- Generated sources (`ai-editing-worker`'s QuickJS sandbox, `mcp-chatgpt-worker`'s
  tool catalog) are rebuilt by a `prebuild`/`generate` script; never hand-edit.
- `sync-service` is Rust compiled to wasm on Durable Objects with its own
  OTLP export and a `wrangler.docker.toml` for the local stack; read its
  `AGENTS.md` before touching it.

## Test

`bun run type-check` and `bun run test` (vitest) in the worker's directory.
Run it locally with `wrangler dev --env local` (`bun run dev` where defined) or
inside the local stack, and find its spans in Tempo
([`live-debug`](../live-debug/SKILL.md)).
