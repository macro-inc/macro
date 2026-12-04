# agent-permissions

Per-agent permissions over the SDK methods an agent's programs call (kinds
read / write / send / delete, states allow / ask / deny), behind
`enable-agent-permissions`. This folder holds the chat cards; the settings
page lives beside them.

## Gotchas

- Wire shapes (hold arguments, receipt `permission`, ShowPermissions and
  ChangePermissions results, the policy API) are local until the harness
  generates them: types in `core/model.ts`, decoders only in `queries/wire.ts`,
  the policy client in `queries/policy-client.ts`. Swap those for generated
  ones; nothing else parses the wire.
- A `macro-sdk` hold stays answerable whatever the flag says (a run waits on
  it); only "Edit permissions" waits for the flag, since its page is flagged.
- "Edit permissions" opens Settings → Agents with the settings pane's
  `agent-permissions` search namespace (`core/settings-link.ts`); the Agents
  page reads it to expand that agent.

## Checks

From `apps/web`:

- `bun run test src/features/agent-permissions`
- `bunx playwright test --config src/features/agent-permissions/browser-test/playwright.config.ts`
  (`AGENT_PERMISSIONS_SCREENSHOT_DIR=<dir>` saves every card state)
