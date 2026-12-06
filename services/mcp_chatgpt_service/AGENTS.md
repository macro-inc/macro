# mcp-chatgpt-worker

Role model for `pattern-cloudflare-worker`; keep it exemplary, change the skill when you change the shape.

The MCP server ChatGPT connects to: a Cloudflare Worker serving the tools
`packages/sdk-mcp` generates from the SDK over stateless Streamable HTTP at
`/mcp`. Each call runs the SDK as the bearer token's user, so the backend's
permission checks and agent attribution apply. The OAuth authorization server
is the MCP broker (`services/mcp_auth_proxy_service`).

## Gotchas

- ChatGPT never sees a user id or email: every `macro|<email>` and email in a
  result becomes a person token (`src/person-tokens.ts`), and a token in a
  call's arguments turns back into what it replaced before the call runs.
  Tokens are AES-GCM under `PERSON_TOKEN_KEY`, bound to the viewer, with no
  stored map; `people_read` is the one tool that resolves one. OpenAI rejected
  a submission for returning identifiers the request didn't need.
- `PERSON_TOKEN_KEY` is required in dev and prod (the Worker refuses to start
  without it); rotating it voids every token ChatGPT holds.
- `RESOURCE_URL` and `AUTHORIZATION_SERVER_URL` mirror
  `McpChatgptServiceUrl` and `McpPublicUrl` in `crates/platform/config/service_urls`;
  change them together. `MACRO_HOSTS` (JSON) only points a local run at a
  named stack.
- `TOOL_GROUPING` switches between entity tools and one tool per operation;
  both lists are snapshotted in `packages/sdk-mcp`.
- `/.well-known/openai-apps-challenge` returns the `OPENAI_APPS_CHALLENGE`
  secret, which OpenAI checks to verify the domain before an app submission.
- Each deploy first checks the env has the secrets in
  `scripts/check-deploy-secrets.mjs`; a missing one fails the job and leaves
  the live version serving.
- The SDK is imported by relative path from `packages/sdk/src`; SDK changes
  reach this Worker on its next deploy.

## Checks

- `bun run type-check`, `bun run test` (both generate the SDK tool catalog
  first; need `bun install --frozen-lockfile` in `packages/sdk`).
- `bunx wrangler deploy --dry-run --env dev --outdir <dir>` bundles without
  deploying.
