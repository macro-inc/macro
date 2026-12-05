# goalert-bot

A Cloudflare Worker that turns GoAlert outgoing webhooks into Macro Alerts
channel posts, one thread per alert, through the Macro SDK (KV map
`alert:<AlertID>` → posted message). `README.md` has the payload → channel
effect table, auth and setup. Which alerts page lives in `infra/stacks/monitoring`
(Datadog) and the observability stack.

## Checks

- `bun test` and `bunx tsc --noEmit --project tsconfig.json`, from here.

## Gotchas

- GoAlert abandons a webhook after ~3s and never retries: keep a request to one
  KV read (or one `ServiceSummary` Durable Object call), parallel channel calls,
  and one KV write. Anything slower (GoAlert API reads) runs after the response
  through `waitUntil` and must never block or fail the post.
- GoAlert API keys are bound to one query: changing `UNACKNOWLEDGED_ALERTS_QUERY`
  needs a new `GOALERT_API_KEY` created with the new text.
- Import `@macro-inc/observability/worker` only from `src/worker.ts`: it loads
  `cloudflare:workers`, which Bun tests cannot resolve. Spans elsewhere use
  `Telemetry` from `@macro-inc/observability` (`src/traced.ts`).
- The bot is user-owned and acts as its owner (`ACTING_USER_ID`, a secret, never
  committed). Without `requestedAs` the SDK falls back to the channel webhook,
  which cannot thread, edit or react.
- The resolved edit drops the `here` mention; a bot edit carrying mentions can
  notify again.
- The SDK is imported by relative path from `packages/sdk/src`, like
  `anthropic-status-bot`; SDK changes reach this worker on the next deploy.
