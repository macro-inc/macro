# Status

Last updated 2026-12-03 by Tod. What must be proven, milestone by milestone,
and what each waits on: the **[roadmap](docs/roadmap.md)** ("Where each
stands"). Every app and why it's in or out: the [catalog](docs/catalog.md).
Vendor records: `connect/submissions/*.md`. History: `git log`.

Connect runs on dev (`https://connect.dev.macro.com`) and prod
(`https://connect.macro.com`). Green `main` deploys dev, then prod. Both list
the same 56 live apps; dev also serves pending Recruit CRM, Dialpad and Canva
for their consent checks. Prod has no users of Macro's yet. Goal: Macro's
users off Pipedream for the apps they use or want. Who moves, and when, is
Eric's call.

## Done

- **Exa can be re-consented again** (2026-12-03): `auth.exa.ai` now puts every
  sign-in behind an invisible Turnstile; the way through is in the
  [runbook](docs/runbooks/prod.md#grants-that-die-on-a-clock). Dev's Exa was
  re-consented that way the same day; prod's Exa grant (2026-11-16) still
  refreshes.
- **A refresh outlasts one vendor blip inside the request** (2026-12-02): a
  refresh someone's call waits on now gets four tries over up to 20 s (each try
  cut off by then, so Macro's 30 s clients get an answer), honouring
  Retry-After, where the shared patience had three in 10 s. Exa's two 429s with
  Retry-After 5 (2026-12-01) and Google's 500 after 10 s (2026-11-25), each of
  which reset M3, now refresh on the next try; past 20 s it's still
  "unavailable" and the grant is kept. The keep-alive sweep keeps the short
  patience.
- **The connect funnel is counted** (2026-12-01): every connect attempt
  records its steps (`started`, `sent_to_vendor`, `returned` with the vendor's
  error, `installed` with Slack's team id, `failed`, `first_tool_call`) in
  `funnel_events`; `GET /v1/operator/funnel` gives per-step counts by
  workspace and where each attempt stopped. For the Slack tester study
  ([beta-study.md](submissions/slack/beta-study.md#reading-the-funnel-2026-12-01)).
- **Refresh alarms tell a dead grant from a down vendor** (2026-11-23): a
  refresh the vendor failed (5xx, timeout) logs `grant refresh unavailable`,
  not `grant refresh failed`, so the minute-by-minute retries of one grant
  behind an outage no longer trip `refresh-failures`. Two alarms of its own:
  a vendor failing every hour for 6 hours, and over 600 in an hour (many
  grants stuck at once). Ended grants and Connect's own errors still alarm.
- **Each connection says whether it serves the API** (2026-11-22): every
  connection listing carries `access` (`["mcp"]` or `["mcp", "api"]`) from the
  user's stored grants, matching token export: Granola without its key lists
  MCP only and exports 409. `connect_client` has `serves_api()`. The users
  page no longer lists hidden `<app>:api` rows.
- **One rule for a vendor's failure** (2026-11-22): every call Connect makes
  to a vendor (token exchange, refresh, revoke, client registration, Stripe,
  the API connectors) reads its failure through `domain::vendor`. No answer, a
  timeout, a 5xx, a 408 or a 429 is the vendor failing: tried again where a
  resend is safe (three tries within 5 s), else "try again"; never ends a
  grant. Any other 4xx is a refusal: sent once, and a refused grant or client
  is the user's to reconnect. A 429 at a token endpoint is now retried.
- **Every connect span logs one outcome** (2026-11-22): session create,
  authorize and callback no longer pre-fill outcome="error", so a good
  consent no longer logs an error beside its real result.
- **A vendor blip doesn't fail a refresh** (2026-11-21): a token endpoint
  that fails (no answer, timeout, 5xx) is tried three times within 5 s;
  refusals still once. Refresh logs carry one outcome and the vendor's status.
- **Disconnect never revokes someone else's grant** (2026-11-18): every
  revocation entry records whether a revoke kills one token or the vendor
  user's whole grant; whole-grant vendors (Google, Slack, Meta, Pipedrive)
  wait while another live connection is the same vendor user. Google apps ask
  for `openid` to tell. Dev can't see prod's connections.
- **M1, fast local loop** (2026-11-12): the real Connect against vendor mocks,
  one command.
- **Prod stands up on its own**: alarms on 5xx, refresh failures, vendors down for refreshes, and
  `/health`; a 300-user load run; a restore rehearsal; a scheduled live check
  against connect@'s test grants.
- **Macro end to end on dev**: Macro's agent reads through every live app with
  a grant, 32 of 32.
- **Catalog**: 57 live (Wispr Flow, 2026-12-04). Pipedream's usage list is worked
  to the end (batch 11). Meta Ads runs on Macro's own Meta app (#241), live only for people with a
  role on the app until Meta App Review.
- **Outside customers on dev (M8)**: accounts, keys, metering, and
  self-serve signup that proves the email (#237, #238). A customer's
  own OAuth app is proven on a real vendor: a test company's Dropbox app
  named on the consent screen, a read through the gateway, and a natural
  refresh through the customer's client ([roadmap M8](docs/roadmap.md)).
- **CASA pre-scan**: security headers, no inline code, and the two DAST
  findings fixed (#240); the scan is recorded for Google (#242).
- **Google Drive verified** (2026-11-25): Google approved the `drive` scope on
  its own project after CASA AL1; any Google account can connect, no
  100-user cap, no unverified-app screen. Reverification is yearly, ~2027-11.
- **Filed**: the ChatGPT plugin (2026-11-13), Slack's MCP exception case
  (refused 2026-11-17).

## In flight

- **Clocks** (nothing to do but not break them): M3's seven days of clean dev
  live checks, to 2026-12-11 16:42Z (reset on 2026-12-04 by HighLevel refusing dev's
  grant in a shape Connect didn't read as a dead grant, now fixed, and the
  connection deleted since HighLevel can't be consented; every dev grant was rechecked to last
  past the old end on 2026-12-03; before that an Exa 429 on 2026-12-01, after
  a Google 500 and an Exa outage on 2026-11-24 and 25; M2's seven green fuzz nights ended 2026-11-20 and
  M4's seven days of Google refreshes on prod ended 2026-11-19: both done) (dates from
  connect/docs/roadmap.md "Where each stands", which wins).
- **Other Google apps**: Google made its Workspace MCP servers GA
  (2026-11-24). Docs and Sheets moved onto Drive's verified project and
  `drive` scope (2026-12-05): any Google account. Gmail and Calendar's project
  went External, In production the same day: any account, but unverified (100
  users ever, a warning screen) until Google verifies it
  ([record](submissions/google.md#workspace-mcp-ga-2026-11-24)).
- **Slack**: Connect's own app, 2 active workspaces and 3 users (2026-12-03)
  against the Marketplace's bar of 10 workspaces or 20 monthly users. Slack
  refused an exception (2026-11-17). A paid Prolific study for testers went up
  2026-12-02 on Eric's order and sits in Prolific's review
  ([study](submissions/slack/beta-study.md)). Case 483073428 now carries our
  proposal: 20 MAU as the bar, our own workspaces excluded, a paid tester
  counted only after a real tool call and a week still installed; answer due
  by 2026-12-08 ([record](submissions/slack.md)). The submission shows Macro
  Connect, not Macro.
- **Vendors waiting on a reply**: ChatGPT plugin review, Figma, Discord,
  Zendesk's sponsored account.
- **Meta Ads**: App Review filed 2026-11-19, no answer; status check due
  2026-12-05 ([record](submissions/meta.md)). Until approved, only people with
  a role on the app can consent.
- **HighLevel**: now an API connector over HighLevel's REST API on Connect's
  own Marketplace app (Eric, 2026-12-04). Dev consent and read pass
  (2026-12-04); prod has the credentials. Pending until HighLevel publishes
  the app: a draft installs only in our own agency
  ([record](submissions/highlevel.md)). Until then it stays on Pipedream.
- **Recruit CRM**: asked for by a paying Macro customer; pending, previewed on
  dev. No test account: the trial form stops at a math CAPTCHA, support
  won't create one, and MCP needs a paid Pro seat, not the trial (2026-12-04)
  ([catalog](docs/catalog.md#recruit-crm-2026-12-02)).
- **Float**: live 2026-12-02 once Float allowlisted Connect's callbacks; dev live
  check reads `get_people_list`. The test team's trial ends ~2026-12-16.
- **HubSpot**: live 2026-11-14 on Connect's own MCP connector; consent says
  "unverified app" until HubSpot verifies it.
- **PayPal**: live 2026-11-14 (catalog batch 10): signup with Connect's own
  number, consent and `list_invoices` on dev.
- **Netlify**: live on dev and prod 2026-11-21; dev's grant refreshed, prod
  consented under Connect Check. From 2026-11-23 Connect refreshes a grant
  before its refresh token ends even if nobody uses it (`refresh_by`, swept
  every minute): Netlify's seven-day rolling refresh tokens no longer
  kill a grant left alone for a week. A refresh the vendor failed (no
  answer, 5xx, 429) is due again a minute on, so a refresh token rotated by
  an answer Connect never got is reclaimed inside the vendor's reuse
  interval (Atlassian's outage of 2026-11-23 killed dev's Jira that way).
- **Blocked**: Shopify, no supported solver.
- **Stripe**: grants on dev (2026-11-15) and prod (2026-11-16), connect@'s
  sandbox only, Read access; both live checks and Macro dev end to end pass
  with `list_available_accounts_or_orgs`. Both grants end about 14 days after consent
  (prod's died 2026-11-30); re-consented 2026-11-30, re-consent by 2026-12-11
  ([runbook](docs/runbooks/prod.md#grants-that-die-on-a-clock)).

## Next

- M5, the cutover gate, once the clocks run out: everything left on it is
  Eric's (below).
- The usage list is done (catalog batch 11): new apps come from a vendor opening
  a gate, a named ask, or Eric naming an API connector, each with one dev
  consent and one real read before it goes live.
- Answer Google, OpenAI, and Slack the day they write.

## Human queue

Eric. Each is one sitting.

- [ ] Merge Macro's PRs for Connect (M5), both open, green and mergeable:
      dev URL https://github.com/macro-inc/macro/pull/9640, org-setup rows
      https://github.com/macro-inc/macro/pull/9643. The setup poll
      (https://github.com/macro-inc/macro/pull/9603) merged 2026-11-24.
      Reconnect prompts landed with
      https://github.com/macro-inc/macro/pull/11832, so
      https://github.com/macro-inc/macro/pull/9476 is closed; the sign-in
      choice landed with https://github.com/macro-inc/macro/pull/9874, so
      https://github.com/macro-inc/macro/pull/9625 is closed.
- [ ] Rollback rehearsal (M5): flip `macro-connect` on, then off, for one dev
      user with a Pipedream connection, or say Tod may for a dev-only user
      ([steps](docs/runbooks/prod.md#rolling-a-user-back)).
- [ ] Say Tod may remove connect@'s 2026-11-11 Slack test grant under Macro's
      prod customer, so its key reads 0 users (M5). A write on prod.
- [ ] Pipedream's billed active users for the kept apps (M6): the number on
      Pipedream's billing page, for `connect/tooling/m6-readout.ts --pipedream-users`
      ([readout](docs/testing.md#m6-readout)). Needed only once cohorts move.
- [ ] Outside customers (M8): whether prod opens signup, after the legal
      review [the plan](docs/plan.md#risks) asks for.
- [ ] ChatGPT plugin: approved 2026-11-21, not published. A go to publish it,
      timed with OpenAI's comarketing ([record](submissions/chatgpt_plugin.md)).
- [ ] Zendesk: Coparse's proof of business, for the global OAuth client
      ([record](submissions/zendesk.md)). The account is sponsored now, no trial end.
- [ ] Autodesk: one dev consent as connect@ through Connect; Autodesk's sign-in
      shows an hCaptcha image puzzle on every route in Connect's browser. Then
      `autodesk` goes live from branch `tod/autodesk-live`
      ([record](submissions/autodesk.md)).
- [ ] Dialpad: approve connect@'s join of Macro's office, or consent once
      yourself on dev ([record](submissions/dialpad.md)).
- [ ] Asana: may connect@macro.com join Macro's macro.com Asana org
      ([record](submissions/asana.md))?
- [ ] Datadog US5, for Macro's users: an admin of Macro's own org adds
      `https://connect.dev.macro.com/v1/oauth/callback` and
      `https://connect.macro.com/v1/oauth/callback` under MCP OAuth Redirect
      URLs at us5.datadoghq.com/organization-settings/mcp. Users then pick US5
      under Datadog; the site choice is proven on Connect's own US5 org
      ([record](submissions/datadog.md)).
- [ ] Anthropic plugin: does Macro have a claude.ai Team or Enterprise org, and
      who owns it ([record](submissions/anthropic_plugin.md))?
- [ ] Read the homepage, privacy policy, and terms on `connect.macro.com`;
      Google's reviewers read them there.
- [ ] Rotate the `connect@macro.com` password (shared in a transcript
      2026-10-30) and, if you want, the Connect card.
