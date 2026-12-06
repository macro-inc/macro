---
vendor: dialpad
apps: [dialpad]
state: approved
portal: https://dialpad.atlassian.net/jira/core/form/0a28b2b0-f87e-40b7-907d-ec2ec998090f
account: connect@macro.com
submitted: 2026-11-03
last_contact: 2026-11-09
next_action: a Dialpad user outside a real Macro office consents on dev, then a read; Macro's office needs MCP Early Access for MCP reads
next_action_owner: human
due: 2026-11-14
---

## Why

Macro imports a user's Dialpad calls (details, transcript, AI recap) into
Macro Calls and its CRM (`crates/dialpad_sync`), and agents use Dialpad's MCP
server. Both need Macro Connect's own Dialpad app: the call scopes below are
approval-only, and dynamically registered clients cannot request them.

## Requirements

- [ ] Register an OAuth app through Dialpad's form (above), giving redirect
      URIs and any special scopes
      (https://developers.dialpad.com/docs/oauth). Dialpad returns a client
      ID and secret.
- [ ] Redirect URIs: `https://connect-dev.macro.com/v1/oauth/callback` and,
      once confirmed, `https://connect.macro.com/v1/oauth/callback`.
- [ ] Scope approval by Dialpad's API team (contact in the OAuth guide) for
      the scopes below.
- [ ] MCP tools: the user's company must be in Dialpad's MCP Early Access
      Program, or every MCP call returns 403
      (https://developers.dialpad.com/docs/dialpad-mcp-server). The REST API
      used by call sync does not need it.
- [ ] Publishing the app in Dialpad's marketplace is optional and not needed
      for users to authorize it (https://developers.dialpad.com/docs/publish-your-app).
- [ ] Conformance needs a Dialpad account with Dialpad Ai enabled (transcripts
      and recaps), ideally a sandbox (`sandbox.dialpad.com`), plus one
      non-admin user: whether a non-admin may subscribe to their own call
      events is unconfirmed (the API reference marks call subscriptions as
      user access; Dialpad's sample app uses an admin key).

## Scopes

- `calls:list`: list the user's past calls for the first-connect import.
- `ai_recap`: read the AI recap (summary, action items) of past calls; live
  calls carry it in their events.
- `offline_access`: a refresh token, so sync keeps working without the user
  signing in again.

Not requested: `recordings_export` (Macro never imports audio),
`message_content_export` (no SMS).

## Probe (2026-11-02)

1. Server: `https://mcp.dialpad.com/mcp`, hosted by Dialpad
   (https://developers.dialpad.com/docs/dialpad-mcp-server).
2. `initialize` → 401, `WWW-Authenticate: Bearer realm="mcp",
   resource_metadata="https://mcp.dialpad.com/.well-known/oauth-protected-resource"`.
3. Protected resource: `resource` = the MCP URL, `authorization_servers` =
   `["https://dialpad.com"]`.
4. `https://dialpad.com/.well-known/oauth-authorization-server`: authorize
   `/oauth2/authorize`, token `/oauth2/token`, `registration_endpoint`
   `/oauth2/register` (DCR), S256 PKCE, `client_secret_basic` /
   `client_secret_post` only (no public clients), `scopes_supported`
   `openid email profile`.
5. Classified `own_app`, not `dcr`: DCR clients cannot be granted the
   approval-only call scopes.
6. Gates: MCP Early Access enrollment (403 otherwise); 24-hour MCP sessions
   for DCR clients; call subscriptions capped at 100 per company.

## Draft

- App name: Macro Connect
- Description: Macro Connect lets Macro users connect their Dialpad account
  to Macro, so their calls, transcripts and AI recaps appear in Macro's Calls
  and CRM, and Macro's agents can use Dialpad's MCP server.
- Data handling, retention, security contact: reuse `answers.md`.

## Log

- 2026-11-02: Probed; drafted this record.
- 2026-11-03: Scopes and description approved (minimal set: no recordings or SMS export); filing is agent work.
- 2026-11-03: Filed the form as connect@macro.com: Commercial/Third Party,
  Production, scopes Calls List + Offline Access (the form has no AI recap
  option, so the description asks for `ai_recap`), redirects connect-dev and
  connect callbacks, developer "Coparse, Inc. dba Macro" (ISV), API ToS
  accepted. Jira confirmed "We're on it!". Reply goes to connect@.
- 2026-11-05: Dev moved to `connect.dev.macro.com`. This filing quotes the old callback, `connect-dev.macro.com`, which stays served, so nothing filed changes. When this goes live, its id goes in `legacyCallbackApps` until the console has the new callback.
- 2026-11-06: Sweep, nothing changed. There is no portal to read: the form page shows a blank form and no status for what we filed. Searched all of connect@'s Gmail, spam and trash included, from 2026-11-05 04:45Z: nothing from Dialpad. Searching all time for "dialpad" finds no mail at all, so the "We're on it!" of 2026-11-03 was the page, not a message. Next check by due, 2026-11-10.
- 2026-11-07: Sweep. Dialpad answered once: mail from dpt2tickets at dialpad.com, 2026-11-06 22:22Z, authenticated, "We have received your request ... [DEVREL-125] ... Sent to Tier II". It's a Jira automation ack quoting the filing back (app name "[OAuth] Macro Connect", Commercial/Third Party, Production, Calls List + Offline Access, ai_recap asked in the description) and says they'll email once the app is approved and provisioned. So the 2026-11-06 line's "nothing from Dialpad" is out of date: the request is a ticket with Dialpad's developer team now. No portal status to read: the help-center request page needs a Dialpad sign-in we don't have, and the Jira link is Dialpad's internal one. Not replied to. Still `submitted`; next check by due, 2026-11-10.
- 2026-11-08: Sweep, nothing changed. No portal to read: the help-center request needs a Dialpad sign-in we don't have. No mail from Dialpad since the 2026-11-06 DEVREL-125 ack (Tier II); they said they'd email on approval. Due stays 2026-11-10.
- 2026-11-09: Sweep, nothing changed. No portal to read (the help-center request needs a Dialpad sign-in we don't have). Live metadata unchanged: `mcp.dialpad.com` points at `dialpad.com`, which offers DCR with `openid email profile` only, so the call scopes still need the approved app. Vendor mail not checked in this sweep. Due stays 2026-11-10, when the no-credentials check falls due.
- 2026-11-10: Sweep, nothing changed. No portal to read (the help-center request needs a Dialpad sign-in we don't have). DEVREL-125 is with Tier II, who acked on 2026-11-09 with a generic "will review" and asked for nothing. Live metadata unchanged: `dialpad.com` still offers DCR with `openid email profile` only. Vendor mail not checked in this sweep (the mail watcher has it). One day after Tier II's ack is too soon to chase, so the no-credentials check moves to 2026-11-13.
- 2026-11-11: Sweep. Approved. Dialpad mailed connect@ twice on DEVREL-125, both authenticated dpt2tickets at dialpad.com: 2026-11-09 18:29Z Tier 2's generic "will review", then 22:26Z "your access request has been granted", with the production client ID and secret in a Google doc they link. The 11-10 line read only the first and didn't check mail, so it missed the grant. The mail doesn't say whether ai_recap was granted. No portal to read; live metadata unchanged (`dialpad.com` DCR offers `openid email profile` only). Not replied to. Next: store the credentials, consent and read on dev, then live; due 2026-11-14.
- 2026-11-11: Granted. Dialpad's Tier 2 (DEVREL-125, 2026-11-09 22:26Z) shared the production client ID and secret in a Google doc shared with connect@ directly (found under Drive's Shared with me, not through the mail's link). Stored as the operator's `CONNECT_DIALPAD_CLIENT_*` and in both stacks' encrypted `ownAppCredentials.dialpad` (#174); dev previews Dialpad and sends the filed `connect-dev.macro.com` callback (`legacyCallbackApps`). Checked on dev: a connect session redirects to `dialpad.com/oauth2/authorize` with `calls:list ai_recap offline_access` and Dialpad takes it to its login page, no client or redirect error. Not consented: Google sign-in as connect@macro.com lands on "We've found an existing office at macro.com ... request to join", which is Macro's real office, and test accounts never join Macro workspaces. Whether `ai_recap` was granted is unknown until a consent. Stays `pending` until a real consent and read; MCP reads also need the user's company in Dialpad's MCP Early Access (403 otherwise).
- 2026-11-12: Sweep, no change. No portal (the help-center request needs a Dialpad sign-in we don't have). DEVREL-125 got Dialpad's satisfaction survey 2026-11-11 15:03Z, so they treat the ticket as closed; the grant stands. Live metadata unchanged (`dialpad.com` DCR offers `openid email profile` only). The consent still waits on a Dialpad user outside Macro's office; due stays 2026-11-14.
- 2026-11-13: Sweep, no change. No portal (help-center request needs a Dialpad sign-in we don't have). Live metadata unchanged (`dialpad.com` DCR offers `openid email profile` only). No Dialpad mail. The consent still waits on a Dialpad user outside Macro's office; due stays 2026-11-14.
