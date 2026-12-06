---
vendor: highlevel
apps: [highlevel]
state: submitted
portal: https://services.leadconnectorhq.com/mcp (HighLevel's MCP server; its OAuth app is HighLevel's own "lc-mcp")
account: connect@macro.com (Marketplace developer account via Google; test agency runs to 2027-05-12, sub-account "Macro Connect Test")
submitted: 2026-11-16
last_contact: 2026-12-05
next_action: Wait for HighLevel's Marketplace review of "Macro Connect" (6b12754fea221a6c31153fc1) version 1.0.0, submitted 2026-12-05 ~10:22Z and "In review"; check My apps > Versions and connect@'s mail on each sweep, answer reviewer questions the same day. Once Live: status live, highlevel off GOING_LIVE and dev previewApps, registry chooser on marketplace.leadconnectorhq.com rechecked, prod consent under Connect Check. If disapproved: fix what they name and resubmit. Ticket #6771472 (lc-mcp) stays open with HighLevel's dev team for their own MCP route; act on any answer there
next_action_owner: agent
due: 2026-12-12
---

## Requirements

HighLevel's MCP server supports DCR, so Connect registers its own client and
nothing goes to review. Consent runs through HighLevel's own Marketplace app
`lc-mcp` and its sub-account chooser.

- [x] DCR client registers (catalog: `dcr`, live since 2026-11-12, #203).
- [x] A consent as connect@ on dev (2026-11-12, sub-account "Macro Connect
  Test"). That grant still refreshes.
- [ ] A consent as connect@ on prod. Blocked: see below.

## Scopes

`crates/connect_registry/apps/highlevel/app.toml`: everything in `scopes_supported` except
the eight the chooser refused on 2026-11-12 (146 scopes).

## Why it stays on Pipedream

Reproduced on dev 2026-11-16 ~15:20Z, consent attempt only, no grant made:

1. Connect redirects to `https://services.leadconnectorhq.com/mcp/authorize`
   with `response_type=code`, PKCE `S256`,
   `resource=https://services.leadconnectorhq.com/mcp`,
   `redirect_uri=https://connect.dev.macro.com/v1/oauth/callback`, and our 146
   scopes.
2. HighLevel's bridge redirects to
   `https://marketplace.leadconnectorhq.com/oauth/chooselocation` for `lc-mcp`
   with `redirect_uri=https://services.leadconnectorhq.com/mcp/redirect` and
   its own 155 scopes, all of `scopes_supported`. Ours are dropped: the 155 are
   our 146 plus the nine below.
3. Next, then the sub-account: the page calls
   `https://backend.leadconnectorhq.com/oauth/authorize?...&location_id=...`,
   which answers 400:

   ```json
   {"error":"invalid_scope","error_description":"Invalid scope(s): wallet.readonly, emails/templates.readonly, emails/templates.write, emails/campaigns.readonly, emails/campaigns.write, emails/stats.readonly, files.readonly, socialplanner/comments.readonly, socialplanner/comments.write"}
   ```

   The chooser stays put: no redirect back, no error shown.

All nine are in both the protected-resource and the authorization-server
metadata (155 scopes each). Nothing on Connect's side changes the request
HighLevel builds, so only HighLevel can fix it: pass the client's `scope`
through, or stop `lc-mcp` asking for the nine.

HighLevel's docs (https://marketplace.gohighlevel.com/docs/other/mcp/) now list only
client-specific v2 servers (`/mcp/openai/v2/`, `/mcp/anthropic/v2`,
`/mcp/cursor/v2`, `/mcp/muse/v2/`), each with its own authorization server
(`/mcp/<client>`, 181 scopes, the nine still listed). Their `register`
refuses any other client: 400 `invalid_client_metadata`, "This MCP client is
not recognized for /mcp/openai/v2", reason `unrecognized_client` (2026-12-01).
So v1 `/mcp` is the only server open to Connect until HighLevel allowlists us.

## Routes tried, 2026-12-04

HighLevel Support's answer (2026-12-04 ~07:27Z: "you are on wrong
url ... only the mentioned urls and clients are supported", pointing at
https://marketplace.gohighlevel.com/docs/other/mcp/) settles what the docs
mean: HighLevel's MCP is for the clients that page names, nothing else.

| Route | Result |
| --- | --- |
| v1 `/mcp` with DCR (catalog entry today) | Unchanged: a fresh client's one-scope authorize still sends `lc-mcp` all 155 scopes, nine refused. |
| v2 `/mcp/{openai,anthropic,cursor,muse}/v2`, DCR | `register` 400 `unrecognized_client` (12-01, rechecked 12-02). |
| v2, CIMD (`client_id=https://connect.dev.macro.com/v1/oauth/client-metadata.json`) | `authorize` 400 `invalid_client` "This MCP client is not recognized for /mcp/<client>/v2", all four. The v2 metadata doesn't advertise CIMD either. |
| Connect's own Marketplace app, token on the MCP | Consent and REST read work; every MCP endpoint refuses the token. See below. |

Connect's own Marketplace app: "Macro Connect", app id
`6b12754fea221a6c31153fc1`, draft, public, Sub-Account target, "Everyone"
can install, white-label listing, made in the connect@ developer account.
Redirects: Connect dev and prod callbacks, plus `http://localhost:8765/callback`
for probing. Client key "connect-3" (`CONNECT_HIGHLEVEL_CLIENT_ID`,
`CONNECT_HIGHLEVEL_CLIENT_SECRET`); earlier keys were deleted, the first
because its secret showed unmasked in a page snapshot. Scopes `contacts.readonly
locations.readonly oauth.write`.

- Installed from the agency view into "Macro Connect Test" (draft apps install
  only in the developer's own agency). `/oauth/token` returns a Company token
  (`userType: Company`, `isBulkInstallation: true`) whatever `user_type` asks;
  the sub-account view's Install does nothing for an agency user.
- `POST /oauth/locationToken` (needs `oauth.write`) turns it into a Location
  token for the sub-account (`scope` gains `oauth.readonly`).
- That Location token reads contacts on the REST API (`GET /contacts/`, 200,
  5 contacts). On `/mcp` and all four v2 endpoints, with or without a
  `locationId` header, `initialize` answers 401 `invalid_token`
  ("Authorization required for protected tools"); the Company token too. The
  MCP takes only tokens from its own authorization servers.

So there's no first-party route without HighLevel: either they allowlist
Connect on v2, accept Marketplace tokens on `/mcp`, or fix `/mcp`'s scopes.
Replied once on ticket #6771472 with all three asks. The one route that works
today is a labelled API connector (Connect's own MCP over HighLevel's REST API,
consent through the Marketplace app above), which needs Eric to name it; going
public with it would also need HighLevel's Marketplace review, and an agency
user's install needs the location-token exchange.

## Log

- 2026-11-12: Live on dev (#203). The chooser refused eight listed scopes
  when Connect asked for all of them; with those eight left out the consent
  went through.
- 2026-11-16 ~14:40Z: Prod consent blocked: the bridge now ignores Connect's
  scopes and sends its own 155, nine refused (the old eight plus
  `wallet.readonly`). Same on dev (#269).
- 2026-11-16 ~15:20Z: Reproduced on dev and captured (above). Reported to
  platform at leadconnectorhq.com from connect@ (Gmail message 1a1e4e61ddd69058):
  the steps, the error, and both fixes; asked which and when.
- 2026-11-16 ~17:30Z: Sweep, no reply. No portal. Only HighLevel marketing mail since the 15:07Z report (mail log, filtered mail). Due stays 2026-11-23.
- 2026-11-18: Sweep, no change. No portal; no reply from platform at leadconnectorhq.com to the 11-16 report, only HighLevel marketing (mail log, filtered mail). Due stays 2026-11-23.
- 2026-11-19: Sweep, no change. No portal; no reply from platform at leadconnectorhq.com to the 11-16 report, only HighLevel marketing (mail log, filtered mail). Due stays 2026-11-23.
- 2026-11-20: Sweep, no change. No portal; no reply from platform at leadconnectorhq.com to the 11-16 report, only HighLevel marketing (mail log, filtered mail). Due stays 2026-11-23.
- 2026-11-21: Sweep, no change. No portal; no reply from platform at leadconnectorhq.com to the 11-16 report, only HighLevel marketing (mail log, filtered mail). Due stays 2026-11-23.
- 2026-11-22: Sweep, no change. No portal; no reply from platform at leadconnectorhq.com to the 11-16 report, only HighLevel marketing (mail log, filtered mail). Due stays 2026-11-23.
- 2026-11-23 ~04:36Z: No reply since the 11-16 report (mail log, filtered mail: only HighLevel marketing). Retried one consent on dev as connect@, sub-account "Macro Connect Test": unchanged. The chooser still gets `lc-mcp` with all 155 scopes (the nine included), and `backend.leadconnectorhq.com/oauth/authorize` answers 400 `invalid_scope` for the same nine; no grant made. Both metadata documents still list 155. Followed up to platform at leadconnectorhq.com from connect@ (Gmail message 1a206b20a2f477f2; a new message, since a reply to our own sent mail isn't possible). Due 2026-11-30.
- 2026-11-23 ~07:50Z: Sweep, no change since the 04:37Z follow-up. No portal; no reply from platform at leadconnectorhq.com, only HighLevel marketing (mail log, filtered mail). Not mailed again. Due stays 2026-11-30.
- 2026-11-24 ~13:12Z: A HighLevel staff engineer replied 2026-11-23 on thread 1a1e4e61ddd69058 with no text, only our 11-16 report quoted. Retried one consent on dev as connect@, sub-account "Macro Connect Test": unchanged. `/mcp/authorize` got our 146 scopes, the chooser got `lc-mcp` with 155, and `backend.leadconnectorhq.com/oauth/authorize` answered 400 `invalid_scope` for the same nine; no grant made. Both metadata documents still list 155. Replied once in the thread to him from connect@, asking which fix and roughly when. Due stays 2026-11-30.
- 2026-11-24 ~18:46Z: Filed support ticket #6771472 (https://help.gohighlevel.com/support/tickets/6771472), as HighLevel engineering asked on thread 1a1e4e61ddd69058 at 14:40Z. Channel: help.gohighlevel.com, the Help Center the agency app's Help & Support panel opens; HighLevel has no general support address. The anonymous form wants a reCAPTCHA Enterprise image challenge, so I signed in to the portal with Continue with Google as connect@ (requester Eric Hayes), where the form has none. Retried one consent on dev first, unchanged: 18:36:28Z `/mcp/authorize` got our 146 scopes (DCR client `mcp_q109Q64DEIfR_7ggJ16jfFybhbJVpdfx86gkjjpQ6NM`), the chooser got `lc-mcp` (`6a16e1b0551371c64b50b47d-mpo1lq93`) with 155, and at 18:37:56Z `backend.leadconnectorhq.com/oauth/authorize` answered 400 `invalid_scope` for the same nine; no grant made. The ticket carries both client ids, our 146 scopes, the 400 body, the timestamps, the agency relationship number and both fixes. Due 2026-11-30 -> 2026-12-01: Thanksgiving week, so give support a working day past it.
- 2026-11-25 ~12:45Z: Ticket #6771472 moved. HighLevel's L1 bot ("Frank AI") answered late 11-24 (about 22:40Z): it reads the report as a backend scope mismatch L1 can't fix, escalated it to the OAuth/MCP platform team with our repro, and says they will follow up with which fix and when. The ticket sat in "Waiting on You", so replied once on the portal (signed in as connect@) that nothing more is needed from us and we'll rerun the consent when it ships. No consent retried: nothing says it's fixed. Due stays 2026-12-01.
- 2026-11-26 ~12:45Z: Sweep, no change. Ticket #6771472 still "Being Processed"; nothing after our 11-25 reply, no platform-team answer. `/mcp/authorize` with a one-scope request still redirects to chooselocation asking lc-mcp's full 155 scopes, the nine refused ones included, so not fixed; no consent retried. Due stays 2026-12-01.
- 2026-11-27 ~09:15Z: Sweep, no change. Ticket #6771472 still "Being Processed"; newest entry is still our 11-25 reply, no platform-team answer (only Black Friday marketing mail from HighLevel). `/mcp/authorize` with a one-scope request still redirects to chooselocation asking lc-mcp's full 155 scopes, the nine refused ones included, so not fixed; no consent retried. Due stays 2026-12-01.
- 2026-11-28 ~07:45Z: Sweep, no change. Ticket #6771472 still "Being Processed"; newest entry is still our 11-25 reply, no platform-team answer (only Black Friday marketing mail from HighLevel). `/mcp/authorize` with a one-scope request still redirects to chooselocation asking lc-mcp's full 155 scopes, the nine refused ones included, so not fixed; no consent retried. Due stays 2026-12-01.
- 2026-11-29 ~00:15Z: Sweep, no change. Ticket #6771472 still "Being Processed"; newest entry is still our 11-25 reply, no platform-team answer (only Black Friday marketing mail from HighLevel). `/mcp/authorize` with a one-scope request still redirects to chooselocation asking lc-mcp's full 155 scopes, the nine refused ones included, so not fixed; no consent retried. Due stays 2026-12-01.
- 2026-11-30 ~00:35Z: Sweep, no change. Ticket #6771472 still "Being Processed"; newest entry is still our 11-25 reply. Freshdesk sent an automated "still working on finding a solution" notice 11-29 12:23Z, no platform-team answer. `/mcp/authorize` with a one-scope request still redirects to chooselocation asking lc-mcp's full 155 scopes, the nine refused ones included, so not fixed; no consent retried. Due stays 2026-12-01.
- 2026-12-01 ~01:10Z: Due today. Ticket #6771472 still "Being Processed", nothing from HighLevel since Frank AI's 11-24 escalation; the old mail thread 1a1e4e61ddd69058 silent since 11-24 (they moved it to the ticket, so not mailed there again). `/mcp/authorize` with a one-scope request still redirects to chooselocation asking lc-mcp's full 155 scopes, all nine refused ones included, so not fixed; no consent retried. Replied once on the ticket portal (signed in as connect@): still broken, a week since the escalation, which fix and roughly when. Due 2026-12-01 -> 2026-12-04.
- 2026-12-01 ~22:35Z: HighLevel answered on ticket #6771472 (mail 1a23349811f75979, 20:26Z, a support specialist): try the documented client-specific v2 endpoints, e.g. `/mcp/openai/v2/`, and if it still fails the MCP team will look at lc-mcp's scope handling; ticket auto-resolves 48h without a reply. Tried it: DCR at `/mcp/openai/register`, `/mcp/anthropic/register`, `/mcp/cursor/register` and `/mcp/muse/register` all answer 400 `invalid_client_metadata` "This MCP client is not recognized" (`unrecognized_client`), so no consent is possible there. Rechecked v1 at 22:33Z: a fresh DCR client's one-scope `/mcp/authorize` still redirects to chooselocation for lc-mcp with 155 scopes, all nine refused ones included; no grant made. The mail isn't DMARC-authenticated, so replied on the ticket portal (signed in as connect@): v2 refuses us, v1 unchanged, either fix or an allowlist for Connect on v2 works, keep the ticket open. Due stays 2026-12-04.
- 2026-12-02 ~01:10Z: The specialist asked on the ticket (mail 1a233ebca9290098, 23:23Z) for a Loom, a sanitized HAR of the 400 `invalid_scope`, and logs of the v2 `unrecognized_client` errors, for their dev team. Reproduced on dev as connect@, sub-account "Macro Connect Test", consent attempt only, no grant: a one-scope (`contacts.readonly`) `/mcp/authorize` 302s to chooselocation with lc-mcp's 155 scopes; after Next and the sub-account, `POST backend.leadconnectorhq.com/oauth/authorize` answered 400 `invalid_scope` for the same nine at 01:06:47Z (cf-ray a6366e55cce2c107-ATL). That 400 carries a `Location` to `/mcp/redirect?error=invalid_scope`, which the chooser never follows. All four v2 `register` endpoints still 400 `unrecognized_client` (01:03Z). Replied once on the portal with the HAR (allowlisted headers only; cookies, auth headers, state and contact fields cut), three screenshots and the v2 request/response log; no Loom. Ticket back to "Being Processed". Due stays 2026-12-04.
- 2026-12-02 ~18:10Z: The specialist replied on ticket #6771472 (mail 1a237ca2bdb4ee99, 17:25Z; confirmed on the portal): thanks for the evidence, escalated to their development team, updates to follow. Ticket status "Escalated"; nothing asked, so no reply. Retried one consent on dev as connect@, sub-account "Macro Connect Test", no grant made: unchanged. chooselocation still gets `lc-mcp` with 155 scopes, and `POST backend.leadconnectorhq.com/oauth/authorize` answered 400 `invalid_scope` for the same nine at 18:07:2xZ. Not live. Due 2026-12-07.
- 2026-12-03 ~01:10Z: Sweep, no change. Ticket #6771472 still "Escalated" (portal, signed in as connect@); newest entry is the specialist's 12-02 17:25Z escalation, nothing asked. A fresh DCR client's one-scope `/mcp/authorize` still redirects to chooselocation for lc-mcp with 155 scopes, `wallet.readonly` included, so not fixed; no consent tried. Due stays 2026-12-07.
- 2026-12-04 ~04:30Z: Sweep, no change. Ticket #6771472 still "Escalated" (portal, signed in as connect@); newest entry is still the specialist's 12-02 escalation, nothing asked. A fresh DCR client's one-scope `/mcp/authorize` still redirects to chooselocation for lc-mcp with 155 scopes, `wallet.readonly` included, so not fixed; no consent tried. Due stays 2026-12-07.
- 2026-12-04 ~08:30Z: Support (07:27Z, confirmed on the portal) said we're on the wrong URL and only the documented clients are supported. Tried every other route ("Routes tried, 2026-12-04" above): v2 refuses DCR and CIMD, v1 unchanged, and HighLevel's MCP refuses tokens from Connect's own Marketplace app even though they read the REST API. No first-party route without HighLevel. Replied once on the portal: we followed the doc, the listed URLs refuse any other client, and any one of a v2 allowlist (redirects and client metadata URL given), Marketplace tokens on `/mcp`, or the `/mcp` scope fix would do; keep it with the development team. Asked Eric whether to build a labelled API connector instead. Due 2026-12-11.
- 2026-12-04 ~23:55Z: API connector (macro-connect#386) live check on dev: PASS, 17 tools, `list_locations` ok, API read ok; `search_contacts` through the gateway ok. Consent through the Marketplace app as connect@ into "Macro Connect Test" gave a sub-account grant. The registry's white-label chooser (`marketplace.leadconnectorhq.com/oauth/chooselocation`) only says "Please login to the CRM" for the draft app; the consent went through `marketplace.gohighlevel.com/oauth/chooselocation` with `version_id` (the v1 path: the `/v2/` chooser installs but never redirects). Prod `ownAppCredentials.highlevel` set (same key). Stays pending until HighLevel publishes the app.
- 2026-12-05 ~08:10Z: Portal checked, no change. Marketplace app "Macro Connect" (6b12754fea221a6c31153fc1) is still Draft in My apps: not yet submitted for review, so that submission is the open step. Ticket #6771472 "Being Processed"; newest entry is still our 12-04 reply, nothing from HighLevel. Left open on purpose: a fix there would give Connect HighLevel's own MCP, and it costs nothing open. Due stays 2026-12-11.
- 2026-12-05 ~10:22Z: Submitted the Marketplace app "Macro Connect" (6b12754fea221a6c31153fc1) for review: Versions now shows 1.0.0 "In review". App review details: an end-to-end video (install on the "Macro Connect Test" sub-account through a demo client on Connect dev, then 16 tool calls) and a scopes video (each of the 15 scopes, its tools, and how data is used), both on connect@'s Google Drive, anyone with the link; test credentials are the API key of dev customer "HighLevel Review" with notes on the connect-session and MCP calls. Before it: a sub-account user (gives the sub-account a personal calendar, so calendar tools return data) and Connect's callback now shows an "Installed" page for a Marketplace-side install (macro-connect#397). Due 2026-12-12 to check the review.
