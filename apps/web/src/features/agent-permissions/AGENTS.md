# agent-permissions

Per-agent permissions over the SDK methods an agent's programs call (kinds
read / write / send / delete, states allow / ask / deny), behind
`enable-agent-permissions`. This folder holds the chat cards and the
settings: the inline panel on Settings → Agents (`views/agent-permissions-panel.tsx`)
and the new-agent form's Permissions section (`views/new-agent-permissions.tsx`).

## Gotchas

- Wire shapes (hold arguments, receipt `permission`, ShowPermissions and
  ChangePermissions results) are local until the harness generates them:
  types in `core/model.ts`, decoders only in `queries/wire.ts`. The policy API
  is on the document storage service (`queries/policy-client.ts`, request
  types from the generated service-storage schemas); its answers are decoded
  in `wire.ts` too, because the generated zod's `uuid()` refuses Macro's fixed
  bot ids. Nothing else parses the wire.
- Macro has two bot ids: the Agents page lists the persona
  (`MACRO_AGENT_BOT_ID`), the policy API answers for `MACRO_NEW_BOT_ID`.
  Compare agents with `sameAgent` / key queries by `policyAgentId`
  (`core/policy-source.ts`).
- An agent on a teammate's computer has no policy (`core/policy-holder.ts`).
- Agents share policies by reference, so an edit updates every cached agent
  policy with that `policyId` (`queries/policy-cache.ts`), not just the one
  edited; a failed edit takes back only its own targets.
- A new agent has no id until it is created: the form keeps the choice and
  `applyNewAgentPolicy` runs after the create call (a plain function; no
  hooks after an `await`).
- A `macro-sdk` hold stays answerable whatever the flag says (a run waits on
  it); only "Edit permissions" waits for the flag, since its page is flagged.
- "Edit permissions" calls `useOpenAgentPermissions()(agentId, { returnTo })`:
  Settings → Agents with the settings pane's `agent-permissions` search
  namespace (`core/settings-link.ts`) on desktop, and `requestAgentPermissions`
  for the phone's settings sheet, which has no URL. The Agents page expands
  that agent and shows "Back to conversation" when `returnTo` is an app path.
- The web, the harness and DSS all read the flag from PostHog per person
  (OFF without a key, local stacks included). Turn it on for your user in the
  stack's PostHog project to test end to end; `VITE_ENABLE_AGENT_PERMISSIONS`
  forces only the web on, and the API then answers 404.
- The Agents page gets the flag and Back from `AgentSettings` (its
  `permissions` prop): `Agents` itself must render without PostHog or a router
  (its tests mount it bare).

## Checks

From `apps/web`:

- `bun run test src/features/agent-permissions`
- `just test-agent-permissions-browser` (suite in `tests/ui/agent-permissions`)
  (`AGENT_PERMISSIONS_SCREENSHOT_DIR=<dir>` saves every card state)
