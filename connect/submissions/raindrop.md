---
vendor: raindrop
apps: [raindrop]
state: excluded
portal: info at raindrop.io
account: connect@macro.com
submitted: 2026-11-03
last_contact: 2026-11-03
next_action: none; Raindrop was cut from the catalog 2026-11-04. A reply from Raindrop gets filed here, not answered.
next_action_owner: none
due:
---

## Requirements

Raindrop advertises DCR (`https://api.raindrop.io/v2/oauth/register`, `none`
token auth allowed), but the register call answers 400 `Only pre-registered
clients are allowed to use DCR, send an email to info at raindrop.io`. The
protected resource is `https://api.raindrop.io/rest/v2`, not the MCP URL
`https://api.raindrop.io/rest/v2/ai/mcp`; check that the token's resource
matches once a client exists. Earlier research noted a Pro plan requirement.

## Log

- 2026-11-03: Probed; pending catalog entry added (`registry/apps/raindrop`).
- 2026-11-03: Emailed info at raindrop.io from connect@macro.com asking to pre-register "Macro Connect" (public client, PKCE, both Connect callbacks) or issue a client_id; said Tod is an agent.
- 2026-11-03: Outbound email stopped; a follow-up, if needed, goes through Eric.
- 2026-11-04: Audit against the sent mail. That email was signed Tod; a reply from connect@ signed Eric at 20:58Z told Raindrop to disregard it. Nothing is open at Raindrop, and it stays cut.
