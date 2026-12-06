---
vendor: vercel
apps: [vercel_token_auth]
state: approved
portal: https://forms.gle/FQ3nYPbovoHvbfmz9
account: team connect-5760 (Hobby, no card), connect@macro.com via Google, SMS check passed with Connect's own number on 2026-11-11
submitted: 2026-11-02
last_contact: 2026-11-11
next_action: none; live on CIMD without review (prod catalog live, prod live check passed 2026-11-15). A form reply in connect@ gets filed here
next_action_owner: none
due:
---

## Requirements

Vercel advertises CIMD and DCR (and `none` token auth), but "Vercel MCP only
supports AI clients that have been reviewed and approved by Vercel"; the
redirect URI must be allowlisted by Vercel's auth server. (Quoted 2026-10-30; the docs now also allow CIMD without review, see Log 2026-11-06.)

- [ ] **Request channel:** the client review form
  <https://forms.gle/FQ3nYPbovoHvbfmz9> (Google Form "MCP Client Directory"),
  linked from [Vercel MCP docs](https://vercel.com/docs/agent-resources/vercel-mcp).
- [ ] **Listing is public:** approved clients appear on Vercel's Supported
  Clients page with the submitted name, description, logo, and wordmark.
  ([form](https://forms.gle/FQ3nYPbovoHvbfmz9))
- [ ] **Account type:** none stated; a Vercel account for `connect@macro.com`
  for conformance.
- [ ] **App fields:** 12 required fields plus optional comments; all in the
  Draft below.
- [ ] **Protocol:** must support the 2025-06-18 MCP auth spec and Streamable
  HTTP. ([form](https://forms.gle/FQ3nYPbovoHvbfmz9))
- [ ] **Required pages:** company URL and client documentation links.
- [ ] **Domain verification, demo video, security review:** none stated;
  Vercel says it approves clients that "meet our standards for authorization,
  data handling, and protocol adherence".
  ([launch post](https://vercel.com/blog/introducing-vercel-mcp-connect-vercel-to-your-ai-tools))
- [ ] **Reviewer SLA:** none published. A community thread shows Vercel Support
  routing client requests to the forum
  ([thread](https://community.vercel.com/t/request-approve-harness-development-for-vercel-mcp-oauth/49282)).
- [ ] **User cap before approval:** zero over OAuth; the current fallback is a
  pasted Vercel access token.
- [ ] **Costs:** none; Vercel MCP is on all plans, under Vercel's AI Product
  Terms. ([docs](https://vercel.com/docs/agent-resources/vercel-mcp))

## Scopes

From `https://mcp.vercel.com/.well-known/oauth-protected-resource` and
`https://vercel.com/.well-known/oauth-authorization-server` (2026-10-30). The
resource advertises only `openid`; access is governed by the user's Vercel team
permissions, not scopes.

- `openid`: the only scope the MCP resource lists.
- `offline_access`: refresh tokens, so connections survive access-token expiry.
- Not requested: `email`, `profile` (not needed), `ema_issuer:manage`
  (unrelated to MCP).

## Draft

Fields of the form as fetched 2026-10-30, in order. Field types: text unless
noted.

| Field | Required | Value |
| --- | --- | --- |
| Primary Contact Name | yes | Eric Hayes |
| Primary Contact Email | yes | connect@macro.com |
| Company/Organization Name | yes | Coparse, Inc. dba Macro |
| Company/Organization URL | yes | https://macro.com |
| MCP Client Name | yes | Macro Connect |
| MCP Client Description | yes | Macro Connect gives products first-party access to their users' tools: it connects users to each vendor's own MCP server over the vendor's OAuth, through OAuth apps Macro Connect owns and operates. Macro is its first customer. *(from plan.md, needs approval)* |
| MCP Client Documentation Link(s) | yes | NEEDS-HUMAN: public docs page |
| Transport Support (checkboxes: Streamable HTTP, SSE) | yes | Streamable HTTP |
| MCP Client OAuth Redirect URI(s) | yes | NEEDS-HUMAN: `connect_api` production host and callback path |
| Server Logo (link to SVG/PNG; consents to display) | yes | NEEDS-HUMAN: logo URL and consent to Vercel displaying it |
| Wordmark (link to SVG/PNG; consents to display) | yes | NEEDS-HUMAN: wordmark URL and consent |
| Client test setup instructions (paragraph) | yes | 1. Sign in to the provided Macro test account. 2. Open Connections, choose Vercel, sign in to Vercel and approve. 3. Ask the assistant to list your Vercel projects and the latest deployment of one. Macro Connect registers with a Client ID Metadata Document (or DCR if Vercel prefers) and uses PKCE. NEEDS-HUMAN: test account credentials. *(draft)* |
| Additional comments (paragraph) | no | Ask which registration method approved clients should use (CIMD, DCR, or pre-registered) and whether the allowlist keys on redirect URI, `client_id` URL, or both. *(draft)* |

## Log

- 2026-10-30: Record created from [the research](../docs/research/vendor-auth.csv).
- 2026-10-30: Found the request channel (Google Form linked from Vercel MCP
  docs), read its 13 fields without submitting, checked live metadata (CIMD
  true, DCR, `none` auth), drafted offline. Nothing submitted.
- 2026-11-02: Submitted the client review form (Google confirmed "Your
  response has been recorded"). Contact Eric Hayes, eric.hayes@macro.com;
  company Coparse, Inc. dba Macro (from macro.com/terms); logo
  `https://macro.com/macro-favicon.svg`; wordmark
  `apps/marketing/src/assets/designs/design-wordmark.svg` via
  raw.githubusercontent.com (the repo is public); docs link the dev demo and
  the `connect/` tree; redirect URIs `https://connect-dev.macro.com/v1/oauth/callback`
  and `https://connect.macro.com/v1/oauth/callback`; test steps through
  `/demo`, with Vercel enabled once allowlisted. Asked which registration
  method and allowlist key Vercel wants.
- 2026-11-02: Sweep: no reply in connect@macro.com (replies go to
  eric.hayes@macro.com, which the operator cannot read). Next check 2026-11-09.
- 2026-11-03: Resubmitted the form with contact email connect@macro.com, so
  replies reach the operator (Google Forms gives respondents no edit link
  here). Same answers as 2026-11-02 except the docs link (now the live demo
  only) and a comment saying it replaces the earlier response. Google
  confirmed "Your response has been recorded".
- 2026-11-05: Dev moved to `connect.dev.macro.com`. This filing quotes the old callback, `connect-dev.macro.com`, which stays served, so nothing filed changes. When this goes live, its id goes in `legacyCallbackApps` until the console has the new callback.
- 2026-11-05: `/demo` now takes a @macro.com sign-in, so this filing's demo link lands on a sign-in page that names connect@macro.com for reviewers. Nothing filed changes, and this app is not live, so no reviewer could have connected it there anyway. If a reviewer asks for access, show it from a staff sign-in (screen share or recording); outside addresses stay out.
- 2026-11-05: The dev demo is gone, so the `/demo` link in this filing no longer serves anything. What was filed stands as filed; the vendor was not contacted. If a reviewer asks for access, it has to be shown another way.
- 2026-11-06: Sweep. The review is unchanged, but the gate may not be. There is no portal to read: filed through a Google Form, which gives no status. Macro Connect isn't on the Supported Clients list. Searched all of connect@'s Gmail, spam and trash included, from 2026-11-05 04:45Z: nothing from Vercel. Vercel's MCP docs now say "you can connect without a review by using a Client ID Metadata Document" and that it supports "clients that use CIMD or that have been reviewed and approved by Vercel", with `logo_uri` a PNG or JPEG under 100 KB. Live metadata still has `client_id_metadata_document_supported: true`. Docs and metadata only: no connection tried, so whether Connect's client gets through is untested. When the wording changed isn't known. Vercel didn't tell us this, so `last_contact` stays.
- 2026-11-06: Tried Connect's CIMD client; it stopped at sign-in because connect@macro.com has no Vercel account. **Ran:** `vercel.com/oauth/authorize` in Connect's browser, signed out, with PKCE, `scope=openid offline_access`, `resource=https://mcp.vercel.com/`. Connect's document and callback on `connect.dev.macro.com`, `connect-dev.macro.com`, and `connect.macro.com` each got "Use your Vercel account to sign in to Macro Connect", the name coming from the document. Controls each got "App configuration error / The app ID is invalid": a `redirect_uri` not in the document, a `client_id` URL that 404s, a `client_id` that isn't a URL. So Vercel reads the document and checks the callback against it, before any review or allowlist shows up. **Didn't run:** sign-in, consent, token exchange, refresh, tool list, any tool call, conformance, anything through the gateway. A gate after sign-in is still possible; only a consent settles it. Vercel stays `pending`, and `connect/docs/catalog.md` stays as it is until then. **Account:** the try was barred from making a new one. No Vercel mail in connect@'s Gmail (any folder), no Vercel among its 43 Google sign-ins, none in `connect-tod`'s GitHub authorized OAuth apps; an email or password account with no mail is the only thing this can't rule out. Continue with Google wasn't clicked, since it might create one. This record's `account` field said connect@macro.com, which was the plan, not a fact; corrected. **`legacyCallbackApps`:** looks unneeded. With CIMD the callback comes from the document, and the new dev host's passed, so no console or filing has to carry the old one. Confirm at consent. The vendor was not contacted, so `last_contact` stays.
- 2026-11-06: Tried to create the one account; Vercel wants a phone number first. **Ran:** `vercel.com/signup`, Continue with Google, connect@macro.com; Google's consent asked for name, picture, and email only, and was approved. Vercel then went to `vercel.com/login/callback/verify/sms`: "Please enter your phone number to verify your login. You will receive a single use code to submit." **Didn't run:** no number entered; GitHub, email, and the other sign-up routes weren't tried; no consent through Connect, token exchange, tool call, gateway call, or conformance. **Not known:** whether an account already exists behind that page, and whether a gate follows sign-in. **Name:** the page never asked for one, so the Eric Hayes field is still to set once in. **For the next try:** `create_session` and `mcp_url` only find `live` apps (`crates/connect_connections/src/domain/oauth`), so dev can't start a consent for a `pending` app; the gateway test needs a build with vercel `live` on dev. Vercel stays `pending`; `connect/docs/catalog.md` and `STATUS.md` are unchanged. `legacyCallbackApps` is still unconfirmed. The vendor was not contacted, so `last_contact` stays.
- 2026-11-07: Sweep, nothing changed (parked; look only). No portal to read (Google Form). Macro Connect still isn't on the Supported Clients list; the docs still say clients can "connect without a review by using a Client ID Metadata Document"; live metadata still has `client_id_metadata_document_supported: true`. No Vercel mail in connect@ since 11-06. Signup still stops at SMS; nothing tried. Next check 2026-11-09.
- 2026-11-08: Sweep, nothing changed (parked; look only). No portal to read (Google Form). The MCP docs (now at /docs/agent-resources/vercel-mcp) still say clients can connect without a review using a Client ID Metadata Document and don't name Macro Connect; live metadata still has `client_id_metadata_document_supported: true`. No Vercel mail in connect@ since the 11-07 sweep. Signup still stops at SMS; nothing tried. Due stays 2026-11-09.
- 2026-11-09: Sweep, nothing changed (parked; look only). No portal to read (Google Form). The MCP docs still say clients can connect without a review using a Client ID Metadata Document; live metadata still has `client_id_metadata_document_supported: true`. Signup still stops at SMS; nothing tried. Vendor mail not checked in this sweep. Parked on a phone number, so the next check is weekly: 2026-11-16.
- 2026-11-10: Sweep, nothing changed (parked; look only). No portal to read (Google Form). The MCP docs still say clients can connect without a review using a Client ID Metadata Document and don't name Macro Connect; live metadata still has `client_id_metadata_document_supported: true`. Signup still stops at SMS; nothing tried. Vendor mail not checked in this sweep. Due stays 2026-11-16.
- 2026-11-11: Sweep, nothing changed (parked; look only). No portal to read (Google Form). No Vercel mail in connect@ since filing (mail log checked back to 2026-11-06, filtered mail included). Live metadata still has `client_id_metadata_document_supported: true`. Signup still stops at SMS; nothing tried. Due stays 2026-11-16.
- 2026-11-11: Account created with Connect's phone (SMS). Consent as connect@ on dev through Connect's CIMD client went straight to Vercel's screen (no review wall; Vercel asked for an emailed code once), `offline_access` only, fixed permissions. Live check PASS, 250 tools, `list_teams`. Vercel is live; the review form needed no answer.
- 2026-11-12: Sweep, no change. No portal (Google Form); live on CIMD since 11-11, so nothing waits on the form. Live metadata still has `client_id_metadata_document_supported: true`. No form reply in connect@.
- 2026-11-13: Sweep, no change. No portal (Google Form); live on CIMD, metadata still has `client_id_metadata_document_supported: true`. No form reply in connect@.
- 2026-11-16: Closed out. `https://connect.macro.com/v1/catalog` lists vercel `live` (cimd); prod live check passed 2026-11-15 04:52Z and 10:44Z (250 tools, `list_teams`). No form reply in connect@. Nothing left to do; a form reply would reopen this.
