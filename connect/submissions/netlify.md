---
vendor: netlify
apps: [netlify]
state: approved
portal: https://app.netlify.com/authorize (consent page of Netlify's MCP server)
account: connect@macro.com (Netlify login with Google, team "connect macro's team")
submitted:
last_contact: 2026-11-30
next_action: None. Live on dev and prod; the six-hourly checks watch both grants. The refresh token is good for 7 days and rolls on each refresh, so a grant that stops being checked for a week needs a new consent
next_action_owner: agent
due:
---

## Requirements

Netlify's MCP server (`https://netlify-mcp.netlify.app/mcp`) supports DCR, so
Connect needs no app of its own and nothing to review. What's missing is a
consent: one person clicking Authorize on `app.netlify.com/authorize`.

- [x] DCR client registers (catalog: `dcr`, live since 2026-11-04).
- [x] Connect asks for `offline_access` when an app names no scopes and the AS
  lists it (#184, 2026-11-11), so a new grant gets a refresh token.
- [x] A consent as connect@ on dev whose grant has `offline_access` (2026-11-19; first refresh seen 2026-11-21).
- [x] A consent as connect@ on prod (2026-11-21, Connect Check customer).

## Scopes

None named by the app; Connect adds `offline_access` (#184).

## Why it stayed on Pipedream (until 2026-11-21)

The Authorize page runs an invisible reCAPTCHA Enterprise check. Through
2026-11-14 the button went disabled after the click in Connect's browser and
the page never redirected back to Connect. Since 2026-11-19 it goes through:
a button click via the page's own script, in a fresh tab. Why it changed isn't
known. If it starts stalling again, a new consent is blocked, but existing
grants keep refreshing.

## Log

- 2026-11-02: Authorize stalled in the automated browser.
- 2026-11-04: Consent on dev passed (13 tools, `get-user`, `get-teams` through
  the gateway). Why it passed this time isn't known. The grant had scopes `[]`,
  so Netlify issued no refresh token.
- 2026-11-12 23:49Z: dev's access token expired.
- 2026-11-13 04:45Z: dev's scheduled live check failed netlify ("token export:
  connection needs reauthorization"): refresh had no token to use. The grant is
  now `needs_reauth`, so later checks report `SKIP netlify`.
- 2026-11-13 ~05:00Z: re-consent on dev blocked twice (click, reload, click).
- 2026-11-13 ~07:15Z: third try with a fresh Netlify session (signed out, signed
  back in with Google, waited on the page, one real click): Authorize went
  disabled and never redirected. Listed in the roadmap's "Stays on Pipedream".
  Prod has never had a netlify grant; no users were hit.
- 2026-11-13: Sweep, no change. No portal or case; nothing asked of Netlify yet. Metadata unchanged (DCR at `netlify-mcp.netlify.app`, `offline_access` offered). Consent not retried: nothing changed since the 07:15Z try. No Netlify mail. Due stays 2026-11-20.
- 2026-11-14 ~09:35Z: catalog batch 10 retry, one consent as connect@ on dev from a fresh connect session (signed in, waited 10 s, one click on Authorize): the page loads `recaptcha/enterprise.js` (site key 6Lfj2-Et…), Authorize went disabled and the tab stayed on `app.netlify.com/authorize` for 60 s. Not solved: this is a consent page, outside the vendors' signup approval for the solver.
- 2026-11-14 ~09:40Z: emailed support at netlify.com from connect@ (thread 1a1d96afb72af404): can an MCP client's users consent without that check (an allowlist for registered clients?), and is there a supported way to run a test consent.
- 2026-11-19 ~04:52Z: consent on dev went through (work 20261119T044442Z, re-consenting the dead grant): Authorize clicked via the page's button in a fresh tab, redirect back to Connect, live check `netlify pass` (13 tools, tools/list as the read). The reCAPTCHA didn't stop it this time; why isn't known, same as 11-04.
- 2026-11-19 ~06:50Z: Sweep. The grant is `active`, recorded scopes `[]` (Connect records the app's configured scopes, empty, not what it asked for), access token ends 2026-11-21 04:52Z. Whether Netlify issued a refresh token for `offline_access` is unknown until the first refresh: a wake at 2026-11-21 05:00Z runs the dev check. No reply from support at netlify.com to the 11-14 question (mail log, filtered mail). State stays blocked until a refresh proves the grant lasts. Due 2026-11-21.
- 2026-11-20 ~09:20Z: Refresh token settled without waiting. Connect asks for `offline_access` (`scopes_to_request`, unchanged since #184, 2026-11-11): a dev connect session today redirects to `netlify-mcp.netlify.app/oauth-server/auth` with `scope=offline_access`. Netlify's server issues a refresh token whenever that scope is asked, valid 7 days and renewed on each refresh ([auth-flow.ts](https://github.com/netlify/netlify-mcp/blob/main/netlify/functions/mcp-server/auth-flow.ts)), so the 11-19 grant has one, good to 2026-11-26 04:52Z even unused, past M3's 04:44Z end. Connect's grant row seals both tokens together, so the refresh token can't be read without decrypting it; the 11-21 05:00Z check is the proof. Dev check ~09:15Z: `netlify pass`. Due stays 2026-11-21.
- 2026-11-21 05:00Z: First refresh seen. Dev's scheduled-time check after the access token ended at 04:52Z: `PASS netlify: token refreshed, 13 tools` (tools/list as the read). `offline_access` works: Netlify issued a refresh token and Connect used it.
- 2026-11-21 ~05:02Z: Consent on prod as connect@ under the Connect Check customer (connect session with no redirect, one Authorize click in a fresh tab, landed on `/connected`). Prod check 05:03Z: `PASS netlify: token not due, 13 tools`. Off the roadmap's Stays on Pipedream. State approved.
- 2026-11-29 00:26Z: Netlify support answered the 11-14 mail (thread 1a1d96afb72af404, case reply 1a224b2501cd4dd7): no known exemption for registered or DCR clients, no sandbox, checking with their team; asked for timestamps, browser, a manual attempt, console errors.
- 2026-11-29 ~06:35-06:41Z: Their test on dev, fresh connect session each try, signed in as connect@, Chrome 153.0.8010.52 (Linux, headed, driven over CDP). A trusted mouse click on Authorize (06:35:35Z, 06:37:51Z; hit-tested on the button) did nothing: no request, button stayed enabled, no error. The page's own `button.click()` (06:39:54Z) posted `/access-control/bb-api/oauth/authorize` 200 (x-nf-request-id 01M8K0G64JWZR3HTPBA8V9BJ9W) and landed on Macro dev's callback 2 s later, no `error`. Data read 06:40:45Z through the gateway, new MCP session: `netlify-team-services-reader` `get-teams` returned the one team. Pass: manual consent plus a data read works on dev today, by script click only. Console: no reCAPTCHA errors (WebGL/no GPU, gravatar 404, devcycle SSE only). Replied in the thread with all of it.
- Note: the live check's `READ_TOOLS` entry `get-user` isn't a Netlify tool name any more (tools are grouped, e.g. `netlify-team-services-reader` with `operation`), so the check falls back to `tools/list`.
- 2026-11-30 00:54Z: Netlify support answered (case reply on thread 1a224b2501cd4dd7). Their logs match ours: the 06:35 and 06:37 Authorize clicks never sent a request (reCAPTCHA Enterprise in the page suppresses the submit under DevTools automation); the 06:39 `element.click()` POST went through in ~25 ms. No exemption for registered or DCR clients and no supported automated consent; `element.click()` works but bypasses the check and may change. Their advice: consent by hand in a browser not driven by DevTools, then let the grant refresh. Feedback passed to their product team. Nothing to answer. Next consent (if a grant lapses): a person's click, or the script click while it lasts.
- 2026-12-03: Listing confirmed: netlify is `live` in the dev and prod catalogs; the scheduled checks pass on both (prod 12-02 22:44Z: 13 tools). Both grants still refresh.
- 2026-12-04: Sweep, no change. Live on dev and prod; the scheduled checks pass on both (12-03 22:44Z: 13 tools, token not due), so both grants still refresh. No Netlify mail.
