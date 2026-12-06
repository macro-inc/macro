---
vendor: zendesk
apps: [zendesk]
state: needs-human
portal: apps.zendesk.com partner portal (Google sign-in as connect@, org "Macro Connect"; Global OAuth); in-product messaging on d3v-macroconnect (agent workspace, profile menu > Help > Get help; conversation "Started Nov 11 at 10:35 PM")
account: d3v-macroconnect.zendesk.com (renamed from macro-10283 on 2026-11-13), connect@macro.com is the admin
submitted: 2026-11-11
last_contact: 2026-11-30
next_action: Zendesk says partner access to Bridge (pre-built provider) comes in the next couple of months; watch the messaging thread for it. Meanwhile file the global OAuth request (apps.zendesk.com > Global OAuth > Request new OAuth, d3v-macroconnect + zdg-macro-connect) once Eric sends Coparse's proof of business (asks.md); on a global client, wire `zdg-macro-connect` into Connect (its secret is Tod's CONNECT_ZENDESK_GLOBAL_CLIENT_SECRET) so an admin only has to make the External AI connection (no OAuth client of their own).
next_action_owner: human
due: 2026-12-15
---

## Requirements

Zendesk's MCP server lives at each account's own address
(`https://<subdomain>.zendesk.com/mcp`), with that account's authorization
server. It advertises CIMD, and refuses clients it hasn't listed: consent
answers "Invalid Authorization Request: No such client" for Connect's two
client ids. Nothing public describes the list or how to get on it.

Zendesk's two ways in, per its support agent (2026-11-12):

- **Pre-built provider**: Zendesk lists the client (Claude is one). What Connect
  asked for. No form or review process named yet.
- **Bring your own provider**: an account's admin makes an OAuth client and an
  External AI connection bound to it. Works today, no approval.

## What Connect does meanwhile

Bring your own provider, per account ([admin setup](../docs/setup/zendesk.md)).
Proven by hand on macro-10283, 2026-11-12:

- Admin Center > AI > External AI is early access; its terms were accepted on
  macro-10283.
- A connection gets its own URL, `https://<subdomain>.zendesk.com/mcp/<id>`.
  Its protected-resource metadata names the same authorization server as the
  bare `/mcp`; the token endpoint is `/oauth/tokens`.
- A token from the admin-made client works on the connection URL (initialize,
  tools/list, a ticket search) and gets 403 "No Headless agent identity found"
  on bare `/mcp`.
- The token endpoint takes the client's secret by HTTP Basic or in the form,
  though its metadata lists only `none`. Scope `read` or `read write`; access
  tokens last 1800 s; refresh tokens rotate.

Test client on macro-10283: `macro_connect_test`, redirect
`https://connect.dev.macro.com/v1/oauth/callback`.

## Log

- 2026-11-11: support at zendesk.com is a robot address. Asked through in-product
  messaging to list `https://connect.macro.com/v1/oauth/client-metadata.json`
  and `https://connect.dev.macro.com/v1/oauth/client-metadata.json`.
- 2026-11-12 00:10Z: a support agent asked which route we meant. Answered:
  pre-built provider, both client ids and redirects; asked for any form.
- 2026-11-12 03:10Z: added that bring-your-own works for us; asked whether a
  global OAuth client's tokens work on MCP and whether connection URLs can be
  made without an admin. No reply yet.
- 2026-11-12: Connect takes an account's own client and connection on the
  connect page, so Zendesk no longer waits on the list.
- 2026-11-12 ~19:45Z: Sweep, no change. The messaging thread's last line is still ours (03:10Z); no answer from Zendesk there or in connect@. The account's trial banner says 13 days left, so it ends about 2026-11-25, and this thread and the test account go with it unless the answer lands first.
- 2026-11-13 ~15:35Z: Sweep, CHANGED. The support agent answered in the messaging thread 2026-11-12 21:34Z: the MCP server (Zendesk Bridge) is still EAP and she is checking whether a pre-built provider process exists; a pre-built provider gets a global OAuth client (one client for all accounts, each user authorizes their own account), but an admin still has to create the External AI connection on every account, since the MCP URL is tied to that connection. Meanwhile: apply for a sponsored developer account, then request a global OAuth client ([sponsored account](https://developer.zendesk.com/documentation/api-basics/getting-started/getting-a-trial-or-sponsored-account-for-development/): rename the subdomain to a `d3v-` prefix, then the Sponsored Account Request Form; [global client](https://developer.zendesk.com/documentation/marketplace/building-a-marketplace-app/set-up-a-global-oauth-client/): local client with a `zdg-` identifier, every field filled, then apps.zendesk.com > Global OAuth). A sponsored account also doesn't expire, which solves the 11-25 trial end. Replied 15:36Z: we will do that, and asked her to keep the pre-built provider question open. Renaming the subdomain breaks dev's BYO connection URL, so it goes with a re-consent.
- 2026-11-13 ~17:45Z: Renamed the account macro-10283 -> `d3v-macroconnect` (Admin Center > Account > Branding). Dev's Zendesk grant was disconnected first, so a scheduled live check could only SKIP it, never FAIL (M3 untouched). External AI early access and the "Macro Connect" connection survived the rename; its URL is now `https://d3v-macroconnect.zendesk.com/mcp/01M76TVG5Z88BAPP8TJFE9XEKM`. Re-consented dev on the new subdomain through the connect page (BYO, `macro_connect_test`); the dev live check at 17:44Z: `PASS zendesk` (12 tools, ticket search), 0 FAIL. The old subdomain no longer resolves to the account.
- 2026-11-13 ~17:50Z: Filed the Sponsored Account Request Form (https://forms.gle/NDkrqK9xkZrnWoyk9) as Eric Hayes, connect@macro.com: App Developer / ISV, no existing sponsored account, subdomain d3v-macroconnect, 5 seats, development of an integration on Zendesk's MCP server. Zendesk notifies by mail when the trial becomes sponsored.
- 2026-11-13 ~17:53Z: Made local OAuth client `zdg-macro-connect` on d3v-macroconnect: name Macro Connect, company Coparse, Inc. dba Macro, description, logo, confidential, redirects `https://connect.macro.com/v1/oauth/callback` and `https://connect.dev.macro.com/v1/oauth/callback`, allowed scopes read and write. (The Admin Center form refused to save, "couldn't be added"; the same client went in through `/api/v2/oauth/clients` from the signed-in session, logo added on the edit page.) Signed up at apps.zendesk.com (Google, connect@; organization "Macro Connect", App Developer, North America, contacts connect@, address 54 W 21st St Suite 503 New York NY 10010) and filled Global OAuth > Request new OAuth. Not sent: it requires proof of business (incorporation document or company registration, JPG/PNG/PDF under 1MB), which only Eric has; Coparse isn't in NY's registry and Delaware's search is behind a CAPTCHA.
- 2026-11-16 ~21:40Z: Sponsored. Admin Center > Billing > Subscription says the account is managed by Zendesk: Zendesk Suite Enterprise, 5 agents, $0/month, 1-year term, next $0 payment 2026-12-14. No trial end; the test account outlives M3's clock (2026-11-23).
- 2026-11-17 16:50Z: The support agent mailed connect@: she chased the Bridge team on the pre-built provider / CIMD client question and will report back. No date.
- 2026-11-19: Sweep, no change. No portal action (the global OAuth request is parked on proof of business, asks.md). No word from the support agent on the Bridge team question since 11-17; only Zendesk trial and onboarding marketing (mail log, filtered mail). Due moved 2026-11-20 -> 2026-11-24.
- 2026-11-25 00:04Z: The support agent, in the messaging thread (mailed to connect@ 00:14Z), passed on the Bridge team's answer: the process for partner access to Bridge, and so for becoming a pre-built provider, isn't ready while the MCP server is early access; they expect it in the next couple of months and will follow up then. Until then: our own account with a local OAuth client, which is what Connect does. Nothing to answer.
- 2026-11-25 ~15:15Z: Account check after the 14-day trial's original end. Admin Center > Billing > Subscription, signed in as connect@: still managed by Zendesk, Suite Enterprise, 5 agents, $0/month, 1-year term, next $0 payment 2026-12-14. No trial, nothing to buy. The Zendesk account executive's trial-pricing mails (2026-11-20, 2026-11-25) are an automated trial sequence that missed the sponsorship; no reply. What uses the account: the dev live check (PASS zendesk at 10:44Z, 12 tools, ticket search), dev's BYO connection on `macro_connect_test`, and the parked global OAuth request on `zdg-macro-connect`. All keep working.
- 2026-11-30: Sweep, no change. No Zendesk mail since the support agent's 11-25 Bridge answer (mail log); the global OAuth request still waits on proof of business (asks.md). Due stays 2026-12-15.
- 2026-11-30 16:13Z: Zendesk support checked in on the CIMD allowlist thread (1a1cd0bedca2e21f) about the support agent's 11-25 Bridge answer; the ticket resolves on its own in a few days without a reply. Our reply was refused (Auto-Submitted). Nothing lost: when partner access opens they follow up, or we ask in in-product messaging. Due stays 2026-12-15.
- 2026-12-05: Portal checked, no change. apps.zendesk.com (Google sign-in as connect@) Global OAuth: no global clients, the request still parked on proof of business (asks.md). Zendesk support's 12-04 17:03Z mail only says the CIMD allowlist ticket closes in 72 hours without a reply; nothing new on Bridge. The dev and prod live checks pass on zendesk (12-05 04:43Z and 06:08Z). Due stays 2026-12-15.
