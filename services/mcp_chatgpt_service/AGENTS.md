# mcp-chatgpt-worker

## What it is

The MCP server ChatGPT connects to: a Cloudflare Worker serving the tools
`packages/sdk-mcp` generates from the SDK over stateless Streamable HTTP at
`/mcp`. Each call runs the SDK as the bearer token's user, so the backend's
own permission checks and agent attribution apply.

## How it works

- `/.well-known/oauth-protected-resource[/mcp]` (RFC 9728) names this
  resource and its authorization server, the MCP OAuth broker
  (`services/mcp_auth_proxy_service`, mounted in the harness at `McpPublicUrl`).
  A request without a bearer gets a 401 pointing there.
- `/.well-known/openai-apps-challenge` returns the `OPENAI_APPS_CHALLENGE`
  secret, which OpenAI's app dashboard checks to verify the domain before an
  app submission (`bunx wrangler secret put OPENAI_APPS_CHALLENGE --env <env>`).
- `/mcp` builds a fresh MCP `Server` per request; `tools/call` picks the
  operation (`op` in `entity` grouping), and `runOperation` validates, calls
  the SDK and shapes the result. One `mcp_chatgpt.tool_call` span per call
  records tool, operation, hint and outcome.
- MCP Events (OpenAI's `events/list`, `events/subscribe`,
  `events/unsubscribe`; the `events` capability in `initialize`): each
  request is forwarded as the bearer to the public MCP server at
  `AUTHORIZATION_SERVER_URL` + `/mcp`, under ChatGPT's method prefix
  (`com.macro/chatgpt/events/subscribe`, also in `Mcp-Method`): the server
  keeps the subscription, answers in the draft ChatGPT follows, and has
  document storage deliver to ChatGPT's webhook (see
  `services/agent_harness_service`'s AGENTS.md). Person tokens in
  `arguments` are revealed first (only there: the callback URL and secret
  go as sent). A public MCP server from before ChatGPT's profile has no such
  methods and answers method-not-found, so it never stores a subscription
  that would deliver unredacted. A result must also name the profile in
  `_meta["com.macro/eventsProfile"]`, which is removed; one without it is
  refused with an internal error. A 401 from the public MCP server or from
  the viewer lookup that opens a person token (an expired or revoked
  bearer) is answered with this server's own 401 and
  `WWW-Authenticate`, so the client signs in again. Otherwise the answer, or
  its error with code, message and data, is relayed as is, its people
  sealed. Span: `mcp_chatgpt.events` (method, outcome).

## Start here

- `src/app.ts`: routes, auth challenge and the MCP handlers, events included.
- `src/config.ts`: bindings, parsed with Zod; a missing value fails loudly.
- `wrangler.jsonc`: per-environment vars and hosts (dev and prod on workers.dev).

## Checks

- `bun run type-check`, `bun run test` (both generate the SDK tool catalog
  first; needs `bun install --frozen-lockfile` in `packages/sdk`).
- `bunx wrangler deploy --dry-run --env dev --outdir <dir>` bundles without
  deploying.

## Gotchas

- `TOOL_GROUPING` switches between entity tools and one tool per operation;
  both lists are snapshotted in `packages/sdk-mcp`.
- ChatGPT never sees a user id or email: every `macro|<email>` and email
  in a result becomes a person token (`person_u_…` / `person_e_…`,
  `src/person-tokens.ts`), and a token anywhere in a call's arguments turns
  back into what it replaced before the call runs, so assigning, mentioning
  and filtering by person still work. Tokens are AES-GCM under the
  `PERSON_TOKEN_KEY` secret, bound to the viewer, no stored map.
  `people_read` (always offered) is the one tool that returns a name and
  email for a token. OpenAI rejected a submission for returning identifiers
  the request didn't need.
- `PERSON_TOKEN_KEY` (`openssl rand -base64 32 | bunx wrangler secret put
  PERSON_TOKEN_KEY --env <env>`) is required in dev and prod; the Worker
  refuses to start without it. Rotating it voids tokens ChatGPT holds.
- `RESOURCE_URL` and `AUTHORIZATION_SERVER_URL` mirror
  `McpChatgptServiceUrl` and `McpPublicUrl` in `crates/macro_service_urls`;
  change all of them together. Service hosts come from the SDK for
  `MACRO_ENV`; `MACRO_HOSTS` (JSON) only points a local run at a named stack.
- Deploys follow sync-service: every push to main deploys dev (`Deploy on
  Push`), every release deploys prod (`release-production`), and `Deploy MCP
  ChatGPT Worker` can be dispatched by hand. Each run first checks the env has
  the secrets in `scripts/check-deploy-secrets.mjs`; a missing one fails the
  job and leaves the live version serving.
- The SDK is imported by relative path from `packages/sdk/src`; SDK changes
  reach this Worker on its next deploy.

## Related

- Rules: `.agents/rules/config-and-service-urls.md`, `.agents/rules/observability.md`
