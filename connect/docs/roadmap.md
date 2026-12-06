# Roadmap

Written 2026-11-12. Where Connect goes from here, in order, and how anyone can
tell a milestone is done: every "done when" is a test, a check, or a number,
never a feeling. [`STATUS.md`](../STATUS.md) is where things stand today;
[`plan.md`](plan.md) is the scope and guarantees this serves.

The bar behind all of it: Macro moves every user off Pipedream onto Connect,
and a broken connection then is a broken Macro. So the cutover comes after a
readiness gate (M5), and nothing before it is "done" on a mock alone.

A milestone is **unblocked** when nothing in its "needs" waits on a vendor or
on Eric. Work goes to the first unblocked milestone that isn't done; a
blocked one gets its blocker filed (vendor record or Eric's queue) and the
next one gets the work. Waiting on a vendor is never a reason to stop.

## Where each stands

One row per milestone, and the only place its dates are written. Tod's
dashboard draws its roadmap chart from this table on `main`, so a row changes
in the same PR as the fact it records: `Started` when work on the milestone
first landed, `Done` when its last "done when" passed. Neither is ever a
plan. A milestone's state isn't written anywhere: done has a `Done` date,
blocked has a wait on a vendor or on Eric, not started has no `Started` date.

`Waits on` lists what stands between the milestone and done, separated by
`;`, each `kind: what`. The kinds are `clock` (a wait that runs out by
itself; it ends `, until YYYY-MM-DD`, the earliest day it can, if nothing
resets it), `vendor`, `eric`, and `milestone` (an earlier one). Only a clock
has a day. There is no date here for the cutover or for cancelling Pipedream,
because there isn't one: who moves and when is Eric's call.

| Milestone | Started | Done | Waits on |
| --- | --- | --- | --- |
| M1 | 2026-11-11 | 2026-11-12 | |
| M2 | 2026-11-11 | 2026-11-20 | |
| M3 | 2026-10-30 | | clock: seven days of scheduled dev live checks with no FAIL, until 2026-12-11 16:42Z |
| M4 | 2026-11-12 | 2026-11-19 | |
| M5 | 2026-11-04 | | milestone: M1 to M4; eric: Macro's PRs for Connect merged; eric: the rollback rehearsal, which needs the flag; eric: his word to remove the Slack test grant so Macro's prod key reads 0 users |
| M6 | 2026-11-16 | | milestone: M5; eric: who moves, and when; eric: Pipedream's billed active users |
| M7 | | | milestone: M6; eric: Pipedream's account is his to cancel |
| M8 | 2026-11-11 | | eric: opening signup on prod |

Where the dates come from: M1 started with the vendor mocks (#170) and was
done with the local stack (#201). M2 started with the fuzzer (#170) and was
done after seven green nights, 2026-11-14 to 2026-11-20. The last red
night was 2026-11-13's: the fuzz passed, but
`connect/tooling/known-bugs.sh` ran `site::test::dump_pages`, a by-hand page dump
ignored because it writes files, saw it pass, and called it a fixed bug; the
script now runs only `connect bug:` ignores. 2026-11-12's was a real bug
(#215). M3 started with the app registry, the repo's second commit; the scheduled dev check last failed
2026-12-04 16:42Z, so its clock now ends 2026-12-11 16:42Z. That one was HighLevel: dev's
token export answered "Connect is unavailable", and a manual run minutes later failed the same way;
HighLevel had refused the grant's refresh (a 400 whose body names no RFC 6749 error) since its 10:43Z refresh worked, and Connect read a refusal it couldn't parse as its own failure: the grant stayed `active` and every export answered 502. A refusal in no RFC shape now ends the grant (409 `needs_reauth`). HighLevel's consent has been broken since 2026-11-16, so dev's dead connection was deleted and HighLevel is a `SKIP` (no consent) until a consent works again. Every other app passed. Before that, 2026-12-01 10:43Z: Exa: its token endpoint
answered both of the refresh's tries (10:43:10Z, and 10:43:16Z after its own `Retry-After: 5`) with
a 429, on the first refresh dev had asked of it in six hours, so the export answered "unavailable"
and kept the grant; the next refresh worked at 10:44:43Z and a run at 10:45Z passed. Exa did the
same to a manual run at 16:05Z that day. It was found when the clock was read at its old end,
2026-12-02 11:40Z: no wake moved the date the day it failed, again. Every other scheduled run from
2026-11-25 10:43Z to 2026-12-02 10:43Z passed every app it checked, and every nightly run was
green. Before that, 2026-11-25 10:43Z: Google Sheets. Google's
token endpoint took about ten seconds to answer a refresh with a 500, too late in the retry window
for a second try, so the export answered "unavailable" and kept the grant; the next refresh worked
and a run at 10:45Z passed. Before that, 2026-11-24 22:43Z: Exa's bearer-token validation was
down from about 17:00Z to 22:54Z (`mcp.exa.ai` answered 401 to a fresh token, `api.exa.ai` 503 to
any token), and the gateway kept the grant and answered 502. Both were the vendor and Connect
handled both as designed, but a FAIL is a FAIL. Neither reset was written here when it happened,
and the 2026-11-29 recheck below misread the log as clean since 2026-11-23; the clock's end was
checked against every scheduled run 2026-11-30 at 17:40Z. Before those, 2026-11-23 16:43Z, Jira: Atlassian's
token endpoint answered 503s and timeouts from ~14:56Z to ~15:56Z, a refresh it never
answered most likely rotated the refresh token (Atlassian disables the used one and takes
it back only within a ten-minute reuse interval), and nothing tried again until the check,
47 minutes later, got 403. A refresh the vendor failed now sends the grant back to the
keep-alive sweep a minute on (#335); dev's Jira was re-consented. Before that,
2026-11-23 10:44Z. Every scheduled check from
2026-11-22 14:58Z to then failed Granola, and that one Exa too (a 429 its retry ignored, #331).
Granola's grant was fine: #324 made its export the user's own API key, dev's
connection was made before that and has none, so its export answered 409
`needs_reauth` and the check read that as a dead grant. A keyless `[api_key]`
connection is now a `SKIP` with its MCP still read (connect/docs/testing.md), and a
real key on dev waits on a Granola Business account. Before that, 2026-11-19 04:44Z (Datadog US1: its MCP server ended dev's 2026-11-05 grant about 14 days
after consent though it had refreshed every run, re-consented 04:50Z; see the sweep below), so its
clock then ended 2026-11-26 04:44Z. Before that, 2026-11-16 04:43Z (Gmail: a password change on Connect's Google test account
made Google revoke its Gmail grants on dev and prod, re-consented ~04:50Z), so
its clock then ended 2026-11-23 04:43Z. The 2026-11-15 16:43Z and 22:43Z checks
never ran (the check's own build failed); a check that didn't run reports no
FAIL, so they don't reset the clock. Before that, 2026-11-13 04:45Z (Netlify:
dev's 2026-11-04 grant had no refresh token and expired) and 2026-11-12 10:45Z
(Zendesk, a vendor 429). M4 started with #209; prod's Drive
grant was made 2026-11-12 03:55Z. M5 started with Macro's first PRs for
Connect (macro#9496, macro#9500, merged 2026-11-04). M8 started with customer
accounts and metering (#196). M6 started with its readout (`connect/tooling/m6-readout.ts`).

Rechecked 2026-11-29 ~08:10Z for M3's end at 2026-11-30 16:43Z, from dev's
connection list (access-token expiry, last update), dev's `grant refresh` log
lines since 2026-11-28 10:00Z (none `failed` or `unavailable`) and the check
log (wrongly read as every scheduled dev run since 2026-11-23 16:43Z clean: the
2026-11-24 22:43Z and 2026-11-25 10:43Z runs each had one FAIL, above): every grant the dev check reads lasts past the clock. Exa and PayPal,
whose refresh-token lifetimes nothing documents, were re-consented on dev
08:07-08:09Z, and a manual dev check at 08:12Z passed both. Stripe's sign-in failed in the
automated browser (Google "couldn't be authenticated"), so its 2026-11-20
grant rests on Stripe's refresh tokens (wrong: Stripe's MCP grants end about 14
days after consent, rotation or not; prod's died 2026-11-30, see
[Grants that die on a clock](runbooks/prod.md#grants-that-die-on-a-clock)); HubSpot's
don't expire until the app is uninstalled. Datadog's 2026-11-20 00:34Z grants
die about 2026-12-04; Netlify's was re-consented 2026-11-29 06:39Z, token to
2026-12-01; PostHog's token runs to 2026-12-05 and Zendesk's refresh token to
2026-12-27. ClickUp, Slack and Meta Ads don't expire inside it. The newest
other consents (Todoist 2026-11-22, Jira, Confluence and Linear 2026-11-23)
refresh every run, and each vendor's earlier grant (Atlassian's through Jira) lived
over 16 days. For the new end, 2026-12-02 10:43Z: dev's Stripe grant was
re-consented 2026-11-30 17:01Z, and every other date above still lies past it.
For 2026-12-08 10:43Z, rechecked 2026-12-03 ~06:50Z (see below): dev's Datadog grants were
re-consented 2026-12-01 16:02Z and last to about 2026-12-15, and dev's Stripe grant to about
2026-12-14.

Rechecked 2026-12-05 for M3's end at 2026-12-11 16:42Z, from dev's connection list and token
export (access-token expiry, ~03:05Z), dev's `grant refresh` log lines since 2026-12-04 (every one
`ok` but HighLevel's dead 2026-11-12 grant's, above) and the check log (every scheduled dev run
since 16:42Z that day passed every app it checked): every grant the dev check reads lasts past
2026-12-11 18:00Z. Six whose vendors document no refresh-token lifetime would have needed more
days than they had yet lived, so they were re-consented on dev 03:08-03:19Z: Float (its
2026-12-03 grant was planned for a two-day need), Todoist (now Read-only), Linear, Jira, Confluence
and Klaviyo. Each one's previous dev grant had lived 1.9 (Float) to 21 days, against 6.6 left.
Wispr Flow, consented 2026-12-05 01:01Z, has the same unknown and hasn't refreshed through Connect
yet: its first refresh is due at the 2026-12-06 04:43Z run, and Granola, whose authorization server
is the same software (`mcp-auth.*`, `/oauth2/token`, CIMD), has refreshed dev's 2026-11-04 grant
every day since. Float and Wispr Flow are re-consented again 2026-12-08, so neither has to last more
than three and a half days. Datadog's 2026-12-01 grants last to about 2026-12-15 and Stripe's
2026-11-30 one to about 2026-12-14 ([Grants that die on a clock](runbooks/prod.md#grants-that-die-on-a-clock)).
PostHog's token runs to 2026-12-10 06:37Z and then refreshes on a 30-day refresh token from
2026-12-03, by the path proven 2026-11-16. Netlify's seven-day refresh token last rolled 2026-12-03
10:42Z and rolls every two days. PayPal and Exa (2026-12-03) need 8.5 days, and prod's 2026-11-16
grants still refresh at 18. Google's and HubSpot's (2026-11-20) don't expire on a clock; Coda's last
180 days, Vercel's 30, Zendesk's run to 2026-12-31 and Airtable's to 2027-01-30. Dropbox, Pipedrive,
Calendly, GitHub, Trello and Notion refresh every run on grants a month old. ClickUp's, Slack's and
Meta Ads' tokens carry no expiry inside the clock, and Granola stays a `SKIP` (no API key).
HighLevel's 2026-12-04 consent isn't read: the app is pending until its Marketplace review, and its
refresh token lasts a year once it is live. A manual dev check at 03:20Z: 40 pass, 0 fail, 16 skip.

Rechecked 2026-12-03 ~06:50Z for M3's end at 2026-12-08 10:43Z, from dev's connection list
(access-token expiry), dev's `grant refresh` log lines since 2026-11-26 (none `failed`; the only
`unavailable` ones are Exa's on 2026-12-01, above) and the check log (every scheduled dev run
since 2026-12-01 10:43Z passed every app it checked): every grant the dev check reads lasts past
2026-12-08 12:00Z. PostHog's token ran to 2026-12-05 22:44Z, so it was re-consented on dev at
06:37Z: token to 2026-12-10 06:37Z, no refresh needed inside the clock. PayPal and Float were
re-consented 06:40-06:45Z (PayPal's lifetime is undocumented; Float's grant was a day old), and a
manual dev check at 06:45Z passed all three: 40 pass, 0 fail, 16 skip. Exa's
sign-in challenge stopped its re-consent in the automated browser, so dev's 2026-11-29 grant
rests on prod's: prod's Exa and PayPal grants, consented 2026-11-16 and never since, still
refresh at 17 days. The same holds for every other vendor the check reads: prod's grants from
2026-11-12 and 2026-11-16 (Todoist, Linear, Jira, Notion, Vercel, Google and the rest) still pass,
past dev's oldest need (Todoist's 2026-11-22 consent, 16.5 days). Float has no such history, so
dev's Float is consented again 2026-12-06 and only has to last two days. Netlify's seven-day
refresh token rolls on each refresh (last 2026-12-01 10:43Z, next before 2026-12-03 10:43Z);
Zendesk's runs to 2026-12-31, Airtable's to 2027-01-30; ClickUp's token runs to 2036, and
Slack's and Meta Ads' carry no expiry; HighLevel's refresh token lasts a year.

Rechecked 2026-11-20 ~09:30Z for M3's end at 2026-11-26 04:44Z, from dev's own
connection list (every grant's access-token expiry and last update) and the
check log: every grant the dev check reads lasts to then. For the clock's
new end, 2026-11-30 16:43Z, the same holds but for one unknown: PayPal,
Stripe, Exa and HubSpot, re-consented 2026-11-20, need a refresh-token
lifetime of ten days or more (none is documented shorter). Netlify's rolls
and is now refreshed before it ends (#332).

- **Re-consented on dev 2026-11-20 09:10-09:25Z**, so a refresh token with any
  fixed lifetime of six days or more outlives the clock: PayPal, Stripe
  (sandbox, Read), Exa and HubSpot, whose refresh-token lifetimes no vendor
  page states; and every Google grant (Gmail, Calendar, Docs, Sheets, Analytics,
  Search Console, Forms, BigQuery, YouTube, Meet, Tasks, Drive), so the dev
  clock no longer depends on Google's Internal exemption from the 7-day rule.
  Prod's Google grants from 2026-11-13 12:18Z were left alone: their first
  refresh past seven days, at prod's 16:44Z check today, is that proof. The
  dev check after the re-consents: 39 pass, 0 fail, 16 skip.
- **Netlify: a refresh token was issued.** Connect asks Netlify for
  `offline_access` (`scopes_to_request`, unchanged since #184 on 2026-11-11;
  a dev connect session today redirects with `scope=offline_access`), and
  Netlify's server issues a refresh token whenever that scope is asked, valid
  seven days and renewed on every refresh
  ([auth-flow.ts](https://github.com/netlify/netlify-mcp/blob/main/netlify/functions/mcp-server/auth-flow.ts)).
  Unrefreshed, the 2026-11-19 04:52Z one lasts to 2026-11-26 04:52Z, past
  the clock; the first refresh, due 2026-11-21 04:52Z, takes it to 11-28.
  Seen 2026-11-21 05:00Z: dev's check says `token refreshed`.
- **Documented lifetimes past 2026-11-26:** Datadog (US1 and US5) re-consented
  2026-11-20 00:34Z, dies about 2026-12-04; Zendesk 30 days by default
  ([refresh tokens](https://developer.zendesk.com/api-reference/ticketing/oauth/grant_type_tokens/)),
  consented 2026-11-13; Klaviyo until uninstalled or 90 days unused
  ([OAuth](https://developers.klaviyo.com/en/docs/set_up_oauth)); PostHog 30
  days rotating, dev's first refresh at 2026-11-21 ~22:44Z; Vercel 30 days,
  Coda 180, HighLevel a year (below). ClickUp's access token runs to 2036;
  Slack's and Meta Ads' carry no expiry.
- **Grants from 2026-11-03/04** (Airtable, Calendly, Dropbox, GitHub, Granola,
  Jira, Linear, Notion, Pipedrive, Todoist, Trello) have refreshed for 16 days
  on their first consent; only a fixed lifetime between 16 and 22 days would
  end one inside the clock.

What could reset a clock before it ends, checked 2026-11-14 ~20:45Z, with M3's
reset added 2026-11-16. M2 is done (2026-11-20) and M4 is done (2026-11-19); M3 restarted 2026-11-16
04:43Z (Gmail, above). On 2026-11-14: the nightly's 2026-11-14 06:07Z run was green (the
first of seven), every dev check since 2026-11-13 04:45Z has had 0 `FAIL`
(16:44Z today: 35 pass, 20 skip), and prod's Drive grant still refreshes on
the client it was consented on. Each grant the dev check reads was weighed by
its token's expiry, whether it has ever refreshed, and what the vendor says
about refresh-token lifetimes:

- **PostHog: refresh proven on dev 2026-11-16.** Dev's grant had never
  refreshed, so its first refresh by Connect would have landed inside M3
  (token to 2026-11-21 20:42Z), and prod's first comes at its 04:45Z check on
  2026-11-19 (token ends 04:05Z). Proven ahead of both: a throwaway dev grant
  (Macro Connect Test org, read only) had its access token revoked at
  PostHog, the next gateway call got the vendor's 401, and Connect refreshed
  through its own path (`grant refresh ok app_id=posthog`, 07:39:46Z; new
  token, expiry 2026-11-23 07:39Z), then the grant was deleted. The expiry
  trigger runs the same `refresh_grant`. Prod runs the same refresh code (both
  images built 2026-11-15, after the last change to it on 2026-11-14) on its
  own CIMD client, whose document is served. PostHog's refresh tokens last 30
  days and rotate on use
  ([settings](https://github.com/PostHog/posthog/blob/master/posthog/settings/web.py)),
  so prod's 2026-11-12 token and dev's 2026-11-14 one are good past the clock.
- **Google: a password change on the test account revokes its Gmail grants.**
  Drive's survived it: prod's Drive grant refreshed at 04:45Z on 2026-11-16,
  after the change, with no reconnect, so M4 runs on. Whoever changes that
  password re-consents Gmail on dev before the next check.
- **Google: no 7-day limit on any grant a clock reads.** `macro-connect` is
  Internal since 2026-11-13 and its dev grants were re-consented then
  ([record](../submissions/google.md#log)); prod's Drive grant is on
  `macro-connect-drive`, In production since 2026-11-06, where Google's
  7-day rule for Testing projects doesn't apply. Not proven until the checks
  show it: a refresh past 2026-11-20 ~12:18Z on prod's 2026-11-13 grants
  (dev's were re-consented 2026-11-20, above).
- **Netlify: settled 2026-11-21.** Dev's 2026-11-19 grant refreshed at the
  05:00Z check after its token ended at 04:52Z. Prod was consented under
  Connect Check the same morning and passes; Netlify left Stays on Pipedream
  ([record](../submissions/netlify.md)).
- **Access tokens that never refreshed: none at risk.** Rechecked
  2026-11-16 against dev's logs since 2026-11-13: every active grant but
  Slack and ClickUp has a `grant refresh ok`, PostHog's from the probe above.
  Slack and ClickUp never refresh, and neither expires
  inside the clock (Slack's token has no expiry, ClickUp's runs to 2036).
  Every other grant refreshed in a scheduled run in the last two days.
- **Fixed refresh-token lifetimes: none end before 2026-11-20 04:45Z.** The
  newest grants (PayPal and HubSpot 2026-11-14, Zendesk 2026-11-13) would
  have outlived the old clock even at seven days. With M3 now to 2026-11-23,
  a fixed seven-day lifetime from 2026-11-14 would end inside it; every one
  of them refreshes each run, so only a lifetime that doesn't roll with a
  refresh would bite. PostHog's lasts 30 days (above). Of the 2026-11-11/12 grants, Vercel's
  refresh token lasts 30 days, Coda's 180, HighLevel's a year unless used
  ([OAuth 2.0](https://marketplace.gohighlevel.com/docs/Authorization/OAuth2.0/)).
  Klaviyo's and Exa's MCP servers don't document theirs, so both were
  re-consented on dev 2026-11-14 ~20:50Z: even a seven-day refresh token now
  outlives the clock.
- **Trials and accounts: none end inside the clock.** Zendesk's account is no
  longer a trial: Admin Center (Billing > Subscription, read 2026-11-16 21:40Z)
  shows d3v-macroconnect as a Zendesk-managed Suite Enterprise account, 5
  agents, $0/month, 1-year term, next $0 payment 2026-12-14; the sponsored
  request filed 2026-11-13 landed. Exa's balance still can't be read (the
  dashboard fails Vercel's checkpoint, Code 11, rechecked 2026-11-16, and
  `auth.exa.ai` exposes only the team and key names), so it's bounded instead:
  $10 of free credit from 2026-11-11 (Exa's welcome mail), and the check's
  `web_search_exa` with one result is one search at Exa's $7 per 1,000. Every
  dev run since 2026-11-11 and every prod run since 2026-11-16 through
  2026-11-23, plus 100 manual calls, is under 180 searches, about $1.30.
  HighLevel's test agency runs to 2027-05-12, Datadog's US1 and US5 orgs are on
  its free plan, Tod's GitHub token has no expiry.
- **Vendor rate limits:** the check waits out one 429 as Retry-After says
  (at most 30 s), and a second 429 still fails. No 429 since 2026-11-12.
- **Coda: fixed by dropping its read.** Coda's free plan allows 30 tool calls
  a week; 2026-11-15 ~00:10Z its `whoami` answered the cap, so the 04:43Z
  check would have failed. The check now reads Coda with `tools/list`, which
  isn't counted.
- **New consents:** an app consented on dev from now on joins the check at
  once. A grant given without a refresh token (Netlify's way) fails one run
  when its token ends: whoever consents checks for `token refreshed` before
  the clock's end, or re-consents.

Datadog, 2026-11-19: the sweeps above missed it. Its MCP server's refresh
token doesn't roll: dev's grant, consented 2026-11-05 00:22Z, refreshed fine
every run to 2026-11-18 22:34Z and was refused as a dead grant at
2026-11-19 04:43Z, about 14 days 4 hours in, while the same DCR client
consented and exchanged a code minutes later (the refresh span now logs the
vendor's error code, which wasn't kept then). So expect a fixed lifetime of about
14 days. All four check grants were re-consented 2026-11-20 ~00:35Z; the
date to re-consent by is kept in the [prod runbook](runbooks/prod.md)
("Grants that die on a clock"). Netlify's dev grant (no refresh token) had sat
in `needs_reauth` since 2026-11-13, reported as a `SKIP`; re-consented
2026-11-19 ~04:55Z, and a `needs_reauth` connection is now a `FAIL`.

Swept again 2026-11-18 ~23:30Z, after the Slack re-consents, the Stripe
sandbox key rotation and the disconnect changes (#288 to #301). No dev check
has failed since 2026-11-16 04:43Z (latest 22:43Z: 38 pass, 0 fail, 17 skip),
so M3's date stands. Every grant the dev check reads, and prod's Drive and
PostHog, is safe to 2026-11-23 04:43Z:

- **Refreshing every run:** every active dev grant but ClickUp, Slack,
  PostHog and Meta Ads was refreshed by today's 22:35Z or 22:43Z check,
  CIMD and DCR alike, on the code now deployed; prod's the same at 22:33Z.
- **Never refreshed, not due:** ClickUp (token to 2036), Slack (no expiry;
  re-consented 2026-11-18 ~10:10Z dev, 10:52Z prod, and #290 and #301 keep
  disconnects from revoking it), Meta Ads (consented 2026-11-17, a 60-day
  token to 2027-01-16).
- **PostHog:** prod's token ends 2026-11-19 04:05Z and its 04:45Z check is
  its first refresh. PostHog's token endpoint knows both deployments' CIMD
  clients (a refresh with a dummy token answers `invalid_grant`; an unknown
  client gets `invalid_client`), the refresh path is the one proven
  2026-11-16 and used today by every other CIMD grant on prod, and the refresh
  token runs to 2026-12-12. Dev's token ends 2026-11-21 20:42Z, inside M3,
  so prod's refresh tomorrow is the rehearsal: if it fails, dev has 2.5 days
  of warning.
- **M4:** prod's Drive grant is unchanged since 2026-11-12 (no reconnect)
  and refreshed at 22:32Z; M4 is done as of 2026-11-19.
- **Limits:** Zendesk is sponsored (no trial), Coda reads with `tools/list`,
  Exa has had 54 searches in all (about $0.40 of its $10), HighLevel's agency
  runs to 2027-05-12, Datadog's orgs are free.
- **Still open:** Google's Internal exemption from 7-day refresh tokens is
  documented, not yet seen; the first dev refresh past 2026-11-20 12:17Z
  shows it.

## M1. Fast local loop

One command builds Connect, starts its stack, and runs one app's recorded
vendor scenario through the gateway, so a connector change is tested in
minutes, not a deploy.

Done when:
- `just app-check <app>` (or the documented equivalent in
  [`testing.md`](testing.md#running-things-locally)) passes from a clean
  checkout for every `live` app, and fails when the mock's recorded answer is
  broken on purpose.
- It runs in CI on every PR that touches `crates/connect_registry/` or `services/connect_service/`.

## M2. Every known bug fixed, and kept fixed

Done when:
- No `#[ignore = "connect bug: ..."]` tests remain, and `connect/tooling/known-bugs.sh`
  has no known bugs to run (tests ignored for other reasons, like
  `dump_pages`, don't count).
- The nightly fuzz (`nightly.yml`) is green 7 nights running.
- These have tests that reproduce them and pass: a grant whose OAuth client
  vanished answers `needs_reauth`, not a 5xx; a vendor 5xx on refresh keeps the
  grant `active` and retries; a revoked grant answers `needs_reauth` within one
  call; two concurrent calls on a due token refresh it once.

## M3. Kept apps covered

The kept apps ([keep or cut](catalog.md#keep-or-cut-2026-11-04)) are the ones
Macro's users actually have.

Done when, for every kept app:
- it is `live` with a mock profile and observations
  (`every_live_app_has_a_profile_and_observations` passes), and the dev live
  check (`connect_integration --live --json`) reports `PASS` for it on a real
  grant; or
- it is named in [Stays on Pipedream](#stays-on-pipedream) with the vendor
  blocker and its record in `connect/submissions/`.

And: the live check on dev has 0 `FAIL` for 7 days of its scheduled runs.

## M4. Prod proven

Done when:
- Every kept `live` app has a consent on prod as connect@ and the prod live
  check reports `PASS` for each, two scheduled runs in a row.
- An alert fires (CloudWatch alarm, mailed to connect@, which wakes Tod) on
  gateway 5xx rate above 1% over 10 minutes, on refresh failures above 5% over
  an hour, and on `/health` down for 2 minutes; each is proven by triggering it
  on dev.
- A load run against dev holds Macro's peak gateway traffic times three
  (measured from Pipedream's usage) at p99 under 1 s added latency, 0 5xx.
- The prod database restores from its latest snapshot into a scratch stack and
  the restored copy passes the integration suite (restore rehearsal, through
  Pulumi).
- A Google grant refreshes on its own for 7 days on prod without a reconnect.

Where it stands, 2026-11-12:
- **Consents and the prod check: done.** 22 kept apps have a consent on prod
  under the customer "Connect Check". The scheduled check runs every six
  hours against dev and prod; its two prod runs so far, 04:37Z and 10:46Z,
  were each 22 `PASS`, 0 `FAIL`. Netlify and Mercury
  have no prod consent and are in [Stays on Pipedream](#stays-on-pipedream).
  Stripe got its prod consent 2026-11-16: connect@'s sandbox only
  (`livemode: false`), Read access, and the prod check passes it.
  Datadog US5 joined both checks 2026-11-16 on Connect's own US5 org.
- **Past the kept apps: 12 of 13 on prod, 2026-11-16.** Every app that passed
  dev's check but only skipped on prod now has a prod consent as connect@
  under Connect Check, in the same test workspaces as dev: coda, exa,
  google_bigquery, google_forms, google_meet, google_tasks, hubspot, klaviyo,
  paypal, pipedrive, youtube, zendesk. The 14:33Z prod check: 36 `PASS`,
  0 `FAIL`, each of the 12 with its read (Coda's is `tools/list`). Zendesk's
  test client `macro_connect_test` now lists prod's callback too.
  HighLevel can't be consented anywhere right now: its MCP bridge ignores the
  146 scopes Connect asks for and sends its own 155 to the sub-account
  chooser, which refuses nine of them ("Invalid scope(s)", the old eight
  plus `wallet.readonly`). Same on dev; dev's 2026-11-12 grant still
  refreshes. HighLevel's to fix; it stays a prod skip until then.
- **Alerts: done.** The original line said a Datadog monitor; Connect has no
  Datadog account and the alarms are CloudWatch's
  ([runbook](runbooks/prod.md#alerts)). On dev: the 5xx alarm fired 05:57Z and
  the health alarm 05:58Z and again 06:08Z with the listener forced to 503;
  the refresh alarm fired 06:15Z from one test grant revoked at Dropbox (1
  failed of 3). The health and refresh mails woke Tod. The 5xx mail arrived
  before the mail rule that wakes him existed; that rule is the same one, and
  its test uses the 5xx subject.
- **Load: done, within what dev can show.** Peak measured from Macro prod's
  `forward` spans to Pipedream's MCP host: 346 in the busiest ten minutes of
  seven days (2026-11-11), 0.6 a second. Ten minutes at 2 a second: 1,200
  requests, all 200, p99 71 ms. Ten minutes at 20 a second, in case the spans
  are sampled: 12,000 requests, all 200, p99 100 ms, max 579 ms. One task, two
  grants, API connectors only ([what that leaves out](testing.md#load-run)).
- **Restore: done.** Snapshot `rds:macro-connect-prod-db-2026-11-12-04-26`
  restored into the scratch `restore` stack, booted prod's image on it, passed
  the integration suite (14 of 14) and held both of prod's customers; then
  destroyed ([runbook](runbooks/restore.md)).
- **7-day Google refresh: done, 2026-11-19.** Prod's Drive grant under
  Connect Check (connect@) is the same connection it was on 2026-11-12:
  `createdAt` 2026-11-12 03:43Z, scopes unchanged, `active`, no reconnect or
  re-consent since. Every prod check from 2026-11-12 16:44Z to 2026-11-18
  22:44Z passed Drive with a read, and the token export refreshed it on its
  own throughout; the last refresh (`updatedAt`) was 2026-11-18 22:32Z, past
  seven days of the grant's life. No run reported `needs_reauth`.
- **M4 done, 2026-11-19.** The last three prod checks (2026-11-18 16:45Z,
  22:33Z, 22:44Z) each passed every kept `live` app but Netlify and Mercury,
  which have no prod consent and are named in
  [Stays on Pipedream](#stays-on-pipedream); alerts, load and restore are
  done above. The grant's client
  (888284517869) is on `macro-connect-drive`, In production (unverified, 2
  of 100 users) per Audience on 2026-11-12, so Google's 7-day test-user
  expiry doesn't apply. Gmail, Calendar, Docs, Sheets, Analytics and Search
  Console are on `macro-connect`, Internal since 2026-11-13, so no 7-day
  expiry there either; they don't count against M4.

## M5. Readiness gate for Macro's cutover

The gate is the sum of M1 to M4 plus Macro's side. Eric decides who moves and
when; this is what must be true before he's asked.

Done when:
- M1 to M4 are done.
- Macro's PRs for Connect are merged (reconnect prompts, catalog rows, dev URL,
  org-setup steps; [human queue](../STATUS.md#human-queue)).
- A scripted end-to-end run on Macro dev as a flagged user connects each kept
  `live` app and has Macro's agent call one read tool through it, all pass.
- Rollback is rehearsed: turning the `macro-connect` flag off for a user puts
  them back on Pipedream on the next request, with their Pipedream grants
  intact, verified on Macro dev.
- Connect's customer key for Macro's prod exists and reads 0 users.

Where it stands, 2026-11-12:
- **M1 to M4: clocks only.** Seven nights of fuzz, seven days of dev live
  checks, the second prod check, seven days of Google refresh.
- **Macro's PRs: Eric's.** Two are open, green and mergeable: dev URL and
  org-setup rows ([human queue](../STATUS.md#human-queue)). The setup poll
  merged 2026-11-24; reconnect prompts and the sign-in choice landed in other
  Macro PRs.
- **End to end on Macro dev: 37 of 37 pass (2026-11-22 ~02:12Z).**
  `connect/tooling/macro-e2e.ts` ([how](testing.md#macro-end-to-end)) runs as
  connect@, a flagged user, and has Macro's agent make one read through each
  live app with a grant; Macro routes it to Connect with 38 Connect
  connections and 0 Pipedream. PASS: airtable, calendly, clickup, coda,
  datadog, dropbox, exa, github, gmail, google_analytics, google_bigquery,
  google_calendar, google_docs, google_drive, google_forms, google_meet,
  google_search_console, google_sheets, google_tasks, granola, highlevel,
  hubspot, jira, klaviyo, linear, netlify, notion, paypal, pipedrive, posthog,
  slack, stripe, todoist, trello, vercel, youtube, zendesk. FAIL: none.
  The first pass that night failed 10 at random (github, google_meet,
  highlevel, jira, klaviyo, linear, netlify, paypal, slack, zendesk), none of
  them Connect or a vendor: since 2026-11-19 Macro type-checks every agent
  program strictly before running it, and the untyped probe was refused
  unless Macro's agent happened to retype it. The probe is typed now, and a
  refused one reports as such.
  Netlify passes on its 2026-11-19 04:52Z re-consent (`tools/list`); that
  grant refreshed 2026-11-21 ([record](../submissions/netlify.md)).
  Datadog passes on its 2026-11-19
  re-consent.
  Coda once failed: `whoami` answered Coda's free-plan cap of 30 tool
  calls a week, which the six-hourly live check alone nearly spends. Its read
  is now `tools/list`, which Coda doesn't count, and it passed that way. Stripe has had its
  dev grant since 2026-11-15: connect@'s sandbox only (`livemode: false`), Read
  access, read `list_available_accounts_or_orgs`. No grant on dev, so not
  run: mercury, datadog_us5 and meta_ads (no Macro slug), and the cut apps apify, apollo, attio, cloudflare,
  confluence, google_chat, google_classroom, google_slides, grafana, monday,
  quo, sentry, supabase, typeform, webflow. Earlier runs (2026-11-19, 37 of 37; 2026-11-15, 36 of 37 with
  netlify's dead grant; 2026-11-12, 32 of 32, after the gateway asked vendors
  for 2025-11-25 on Macro's 2026-07-28 `initialize`, #213 and #211) are in git
  history.
- **Rollback: not rehearsed, and can't be without the flag.** Macro's backend
  has one switch, the PostHog flag (read at Macro `6ee03dfa1b`: no allowlist,
  setting, or override), and the flag is Eric's. What the code says a rollback
  does: a flagged user's Pipedream connections are hidden and refused, never
  deleted, so with the flag off they list and work again within a minute
  (Macro caches the flag's answer for 60 s). An app the user reconnected
  through Connect is different: Macro overwrote its row and deleted the
  Pipedream grant, so it stays on Connect whatever the flag says. The
  rehearsal is ready to run when Eric flips the flag for one dev user
  ([runbook](runbooks/prod.md#rolling-a-user-back)); `--expect pipedream`
  has not run against a real Pipedream user yet.
- **Macro's prod key: exists, reads 1 user, not 0.** The one is connect@'s own
  Slack test consent from 2026-11-11, made before the "Connect Check" customer
  existed. Removing it is a write on prod and revokes the same Slack token the
  prod check uses, so it waits on Eric's word; then Slack is consented again
  under "Connect Check".

## M6. Macro's users on Connect

Cohort by cohort, on Eric's call; the flag stays his.

Done when:
- Connect's customer summary for Macro shows at least as many active users as
  Pipedream's billed active users for the kept apps.
- Gateway 5xx under 0.5% and refresh failures under 2% for 7 days with every
  cohort moved.
- No Macro bug report about a connection that Connect caused stays open past
  24 hours.

Where it stands, 2026-11-16: nobody has moved, but the first two lines are
measured ([M6 readout](testing.md#m6-readout)). Prod, 2026-11-09 to
2026-11-16:

```
PASS gateway 5xx: 0.002% (3 of 180890), worst day 2026-11-13 0.004%; bar: every day under 0.5%
PASS refresh failures: 0.000% (0 of 229), worst day 2026-11-09 0.000%; bar: every day under 2%
UNKNOWN active users: 1 on Connect with an active kept-app connection (1 with any, summary 1); Pipedream's billed active users not given (--pipedream-users); bar: Connect >= Pipedream
```

The one user is connect@'s Slack test grant (M5). Pipedream's billed active
users are only on Pipedream's billing page, Eric's account: in the
[human queue](../STATUS.md#human-queue). Macro's prod read replica has
Pipedream connection counts ([research](research/README.md)), but those are
grants, not billed users, and reading it is Macro prod. No real
user's traffic is in today's rates yet; the bar counts once every cohort has
moved.

## M7. Pipedream cancelled

Done when:
- Pipedream sees 0 tool calls for kept apps for 14 days.
- Every app in [Stays on Pipedream](#stays-on-pipedream) is either live on
  Connect or accepted by Eric as dropped.
- Macro's `pipedream_mcp` path is deleted and Pipedream is cancelled (Eric's
  account). The $2 per user per month line is gone from Macro's bill.

## M8. Outside customers

Provisioning, keys, and metering are in the API since 2026-11-11.

Done when:
- **Signup**: a new company signs up, gets a key, connects a user, and calls a
  tool, with no one at Connect touching it (scripted on dev).
- **Their own OAuth apps**: a customer registers its own client for an app and
  its users' grants use it (integration test).
- **API next to MCP**: every API connector exports a token that works on the
  vendor's API directly (live check reads one call per connector).
- **Public catalog**: `/catalog` is the public listing, kept in sync with the
  registry by CI. Marketing and any social presence wait on Eric's go
  ([plan](plan.md#scope)).

Where it stands, 2026-11-12 (#216, b08f958, deployed dev and prod 14:11Z):
- **Signup: done on dev; prod stays closed.** `connect/tooling/signup-check.ts`
  ([how](testing.md#signup-scripted)) on dev, 14:15Z: a new company signed
  up, got its key, its user consented at Todoist, and the key read through
  the gateway (`PASS signup: customer 01a1d01a-940b-7820-8b54-a4bf8ae413d1,
  ... todoist connected, 49 tools, find-projects ok`). No operator key was
  used; the consent click was the user's. Prod answers 404 on `/signup` and
  `/v1/signup`: opening it is Eric's call, after the plan's legal review.
  Since 2026-11-13 a company proves its email: signup mails a single-use
  link (SES, from connect@macro.com) and the key gets 403 `email_unverified`
  on connect sessions, token export, and the gateway until it's followed.
  `connect/tooling/signup-check.ts` reads the link from a real inbox. Dev,
  2026-11-13 23:3xZ (#237 deployed): `PASS signup: customer
  01a1d737-9ab4-7310-9b05-30d095f71000, ..., email verified, ...,
  todoist connected, 49 tools, find-projects ok`; the mail went from SES to
  the AgentMail test inbox.
- **Their own OAuth apps: done.** A customer registers a client per app at
  `/v1/account/clients/{app_id}`; its users' consents, code exchanges, and
  refreshes use it, and a company that signed itself up must bring one where
  Connect would use its own app. Integration tests in
  `crates/connect_server/src/oauth_test.rs`, in CI:
  `a_customer_registers_its_own_client_and_its_users_grants_use_it` and six
  beside it (replacement, deletion, a refused client, self-serve, an API
  connector's export, listing). Proven on a real vendor, dev, 2026-11-14: test
  customer "M8 Proof Co" (operator-provisioned) registered its own Dropbox app
  (`z9qm02327h2pntq`, development mode, four read scopes) at
  `/v1/account/clients/dropbox`. Dropbox's consent screen read "M8 Proof Co
  would like to", the grant carried exactly that app's four scopes (Connect's
  own app would have granted eight, writes included), and the live check
  passed through the gateway (`PASS dropbox: 41 tools, get_usage_and_quota
  ok`). Its access token expired at 18:41Z and the next read refreshed it
  through the customer's client (`connect.token.refresh`
  `registration_kind="customer_app"`, `token refreshed`). No bug found; no
  code changed. HubSpot was tried first and dropped: its install step's
  invisible reCAPTCHA refuses the automated browser (`INVALID_RECAPTCHA`),
  so it can't be checked hands-off.
- **API next to MCP: done.** The live check reads each API connector's vendor
  API with the exported token (`API_READS`). Dev, 13:45Z, six of six:
  `google_drive`, `google_meet`, `google_forms`, `google_tasks`, `youtube`
  (`api <googleapis host> ok`), and `slack` (`api slack.com ok`). Meet and
  Tasks got their dev consents for this run. A unit test fails until a new
  API connector has a read. On prod, the scheduled check of 2026-11-14
  16:44Z read `google_drive` (`token refreshed, 14 tools, list_recent_files
  ok, api www.googleapis.com ok`) and `slack` (`token not due, 12 tools,
  list_channels ok, api slack.com ok`), no failures.
- **Public catalog: done.** `connect/tooling/catalog-sync.ts` compares the served
  `/catalog` page and `/v1/catalog` with the registry at the deployed commit,
  and `infra/stacks/macro-connect/deploy.sh` runs it after each deploy. Deploy 43231582265: `PASS
  catalog: 62 apps, 55 live` on dev, `62 apps, 52 live` on prod. Nothing
  links to or promotes the page beyond Connect's own nav.

## Stays on Pipedream

Kept apps that can't be live yet, and why. Each moves to M3 when its blocker
clears.

| App | Blocker | Record |
| --- | --- | --- |
| gmail, google_calendar (for accounts outside Macro's Workspace) | Google's verification of `macro-connect`: until then 100 users ever, behind the unverified-app screen | [google.md](../submissions/google.md#workspace-mcp-ga-2026-11-24) |
| shopify | Shopify allowlists CIMD clients: `setup.shopify.com` answers `unauthorized_client` to Connect's, and there's no public way to apply | [catalog](catalog.md) |
| figma | Waiting on Figma to add Connect as a client of its MCP server | [figma.md](../submissions/figma.md) |
| asana | Eric: may connect@ join Macro's Asana org | [asana.md](../submissions/asana.md) |
| discord | Scope question with Discord support | [discord.md](../submissions/discord.md) |
| meta_ads (for users without a role on Meta's app) | Live on dev and prod for people with a role on "Macro Ads"; everyone else waits on Meta App Review and Macro.com business verification | [meta.md](../submissions/meta.md) |
| dialpad | Client approved 2026-11-11; the consent waits on a Dialpad user outside Macro's office | [dialpad.md](../submissions/dialpad.md) |
| mercury | No account to consent with: Mercury needs a real business | [catalog](catalog.md) |
| highlevel (new consents) | HighLevel's MCP bridge ignores Connect's scopes and sends its own 155 to the sub-account chooser, which refuses nine (`invalid_scope`): no prod consent; dev's 2026-11-12 grant still refreshes. Reported to HighLevel 2026-11-16, followed up 2026-11-23 (still failing) | [highlevel.md](../submissions/highlevel.md) |

## Capacity

Who does the work, and what caps it.

- **Today.** Tod runs as Claude Code on Eric's own Claude login. Each request
  is one work run; its overseer and every builder it fans out (one per piece
  that doesn't share files) run on Claude Opus 5.5 (`claude-opus-5-5`), since
  2026-11-12. Eric's DMs and calls run on Claude Fable 5.2
  (`claude-fable-5-2`). In practice 3 to 5 work runs and up to 3 builders
  each run at once; the machine is shared and its load is the next ceiling.
- **What limits it.** Claude usage on Eric's login: every run, builder,
  reply, call, and heartbeat draws on it, and when it runs out everything
  stops at once.
- **The fix.**
  1. connect@ gets its own Claude plan (Max, top tier) on the Connect card.
     claude.ai blocks connect@'s signup with a challenge no solver takes, so
     that sign-in is Eric's (Tod's asks).
  2. Machine load: a stack a run starts is recorded and stopped when the run
     ends (Tod's own ledger), so parallel runs don't starve each other.
- **Idle isn't a state.** When no work run is going, Tod's heartbeat wakes and
  starts the first unblocked milestone above that isn't done. Waiting on a
  vendor means filing the blocker and taking the next milestone.
