---
vendor: github
apps: [github]
state: approved
portal: https://github.com/settings/applications/3989504
account: connect-tod (GitHub display name "Tod", connect@macro.com; login unchanged)
submitted: 2026-11-03
last_contact: 2026-11-04
next_action: None. Org access granted 2026-11-04
next_action_owner: none
due:
---

## Requirements

Copilot MCP (`api.githubcopilot.com/mcp`) has no DCR or CIMD. GitHub OAuth apps need no review. Macro's own app exists, but Connect needs its own (separate product, separate secrets).

## Scopes

`repo read:org read:user user:email gist notifications project`: the Copilot MCP server's `scopes_supported` minus packages. Expiring user tokens are on (8h access, refresh token).

## Credentials

OAuth app "Macro Connect" (client ID `Ov23lifagDZzlpTlycxq`), redirects connect-dev and connect `/v1/oauth/callback`. Doppler `connect/prd` `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET`; Pulumi dev `ownAppCredentials.github`.

## Log

- 2026-10-30: Record created from [the research](../docs/research/vendor-auth.csv).
- 2026-10-30: Deferred by Eric: v1 reuses Macro's GitHub app; Connect registers its own later.
- 2026-11-03: Registered Connect's own OAuth app under connect-tod (no review needed); registry live.
- 2026-11-03: Live on dev: consent as connect-tod, ~46 tools, `get_me` OK (after #32: token endpoint needed `Accept: application/json`). Consent screen shows macro-inc "Disallowed by org owner": the org restricts OAuth apps.
- 2026-11-04: macro-inc approved the app (GitHub's notice to connect@, 21:41Z). Through the gateway on dev, as `macro|connect@macro.com`, on the grant made before the approval with no reconnect: `get_file_contents` on the private repo `macro-inc/macro-connect` returned main's SHA, `list_pull_requests` on `macro-inc/macro` returned the open PRs.
- 2026-11-05: Added `connect.dev.macro.com` callback to the OAuth app. Nothing filed changed.
