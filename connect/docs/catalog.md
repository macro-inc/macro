# Catalog

The registry is every app in `crates/connect_registry/apps/`. `GET /v1/catalog` lists the
`status = "live"` entries, which customers render; `?status=pending` or `all`
and `GET /v1/catalog/{id}` reach the rest.
On 2026-11-04, 25 of 34 entries are live. Entries with vendor gates remain
pending. Live means the connector works, not that every user can consent:
Google's apps are live for listed test users only
([gates](../submissions/google.md#can-macros-users-get-drive)).

## Keep or cut, 2026-11-04

Eric's call: the apps people use or want, not every Pipedream connector.
Connections are Pipedream grants measured 2026-10-30, not use. Tool-call counts
weren't readable without production access, so grants stand in for use until
someone measures them. The 33 kept entries hold 3,334 of 4,057 connections; the
27 cut hold 104. Datadog came back the same day on Eric's ask.

| App | Connections | Status (2026-11-13) | Decision | Why |
| --- | ---: | --- | --- | --- |
| notion | 683 | live | keep | 10+ connections |
| google_drive | 520 | live | keep | Top priority, Eric 2026-11-04. Not available to Macro's users yet: [Preview terms, verification, CASA](../submissions/google.md#can-macros-users-get-drive) |
| github | 345 | live | keep | 10+ connections |
| google_sheets | 317 | live | keep | 10+ connections |
| gmail | 315 | live | keep | 10+ connections |
| google_calendar | 276 | live | keep | 10+ connections |
| linear | 229 | live | keep | 10+ connections |
| slack | 191 | live | keep | 10+ connections. Since 2026-11-11 an API connector on Connect's own app ([record](../submissions/slack.md)) |
| google_docs | 97 | live | keep | 10+ connections |
| hubspot | 42 | live | keep | 10+ connections. Live 2026-11-14 on Connect's own MCP connector ([record](../submissions/hubspot.md)) |
| figma | 38 | pending | keep | 10+ connections; named by Eric |
| google_analytics | 35 | live | keep | 10+ connections |
| asana | 29 | pending | keep | 10+ connections |
| trello | 23 | live | keep | 10+ connections |
| airtable | 23 | live | keep | 10+ connections |
| todoist | 21 | live | keep | 10+ connections |
| granola | 21 | live | keep | 10+ connections. MCP + API key since 2026-11-22: Macro's Granola sync needs the API, which takes only the user's key ([decision](decisions.md)) |
| calendly | 18 | live | keep | 10+ connections; a Macro engineer connected it on Macro dev |
| jira | 15 | live | keep | 10+ connections; Macro's imports use it |
| datadog | 3 | live | keep | Eric, 2026-11-04: "people were using it". One entry since 2026-12-04: the connect page asks the org's site (US1, US3, US5, EU1, UK1, AP1, AP2), then its admin's callback step ([org setup](#org-setup)) |
| datadog_us5 | 0 | live | keep | `superseded_by = "datadog"` since 2026-12-04: its connections keep working, listings leave it out, and new US5 users pick US5 under Datadog |
| clickup | 15 | live | keep | 10+ connections |
| discord | 13 | pending | keep | 10+ connections; named by Eric |
| stripe | 11 | live | keep | 10+ connections |
| posthog | 11 | live | keep | 10+ connections |
| netlify | 11 | live | keep | 10+ connections |
| google_search_console | 10 | live | keep | 10+ connections |
| dropbox | 10 | live | keep | 10+ connections |
| shopify | 7 | pending | keep | Asked for by two Macro admins, for an ecommerce operator |
| vercel | 5 | live | keep | Named by Eric. Live since batch 4 |
| mercury | 0 | live | keep | Named by Eric; a customer of a Macro admin's wants their business accounts in Macro |
| wispr_flow | 0 | live | keep | Asked for by name in Macro, 2026-12-04 ([Wispr Flow](#wispr-flow-2026-12-04)) |
| meta_ads | 0 | pending | keep | Macro's ads admin wants Pipeboard replaced |
| google_ads | 0 | pending | cut | Dropped by Eric, 2026-11-04 |
| dialpad | 0 | pending | keep | A Macro engineer's Dialpad call sync (macro#9428, open) needs Connect's grant |
| autodesk | 0 | pending | keep | Named by Eric 2026-12-02; Macro's Fusion import uses `autodesk`. API connector on Connect's own APS app ([record](../submissions/autodesk.md)) |
| autodesk_fusion | 0 | pending | keep | Named by Eric 2026-12-02; Macro's Fusion import uses `autodesk`. Autodesk's own Fusion MCP, CIMD behind Autodesk's client allowlist ([record](../submissions/autodesk.md)) |
| apollo | 9 | live | cut | 9 connections, nobody asked |
| cloudflare | 9 | live | cut | 9 connections, nobody asked |
| attio | 8 | live | cut | 8 connections, nobody asked |
| supabase | 8 | live | cut | 8 connections, nobody asked |
| exa | 7 | live | cut | 7 connections, nobody asked. Verified in [batch 5](#batch-5-2026-11-11): consent on dev, `web_search_exa` in the live check |
| google_slides | 7 | live | cut | 7 connections, nobody asked; one less scope for Google's review |
| quo | 6 | live | cut | 6 connections, nobody asked |
| mailchimp | 5 | not listed | cut | 5 connections, nobody asked. Out of the registry since the cut; its server is Claude- and ChatGPT-only ([batch 5](#batch-5-2026-11-11)) |
| raindrop | 5 | not listed | cut | 5 connections, nobody asked; Pro plan and a vendor gate |
| webflow | 5 | live | cut | 5 connections, nobody asked |
| coda | 4 | live | cut | 4 connections, nobody asked |
| confluence | 4 | live | cut | 4 connections, nobody asked |
| canva | 3 | pending | cut | 3 connections, nobody asked; no account possible |
| fathom | 3 | not listed | cut | 3 connections, nobody asked. Out of the registry since the cut; no account: Google sign-up puts a notetaker on connect@'s calendar ([batch 5](#batch-5-2026-11-11)) |
| highlevel | 3 | pending | cut | 3 connections, nobody asked. Verified in [batch 6](#batch-6-2026-11-12): consent on dev, `locations_get-location` in the live check. New consents fail since at least 2026-11-16: HighLevel's MCP bridge swaps Connect's 146 scopes for its own 155 and its chooser refuses nine ("Invalid scope(s)"), so no prod grant ([roadmap](roadmap.md#m4-prod-proven)). Pending again since 2026-12-04, when dev's last grant died: nobody can consent, so it isn't listed ([record](../submissions/highlevel.md)). The same day an API connector on Connect's own Marketplace app ([HighLevel, 2026-12-04](#highlevel-2026-12-04)) |
| pipedrive | 3 | live | cut | 3 connections, nobody asked |
| sentry | 3 | live | cut | 3 connections, nobody asked |
| intercom | 2 | not listed | cut | 2 connections, nobody asked; vendor allowlist |
| klaviyo | 2 | live | cut | 2 connections, nobody asked. Verified in [batch 4](#batch-4-2026-11-11): consent on dev, `get_lists` in the live check |
| square | 2 | not listed | cut | 2 connections, nobody asked; vendor allowlist |
| zendesk | 2 | live | cut | 2 connections, nobody asked. Live in [batch 8](#batch-8-2026-11-12) on each account's own client |
| apify | 1 | live | cut | 1 connection, nobody asked |
| monday | 1 | live | cut | 1 connection, nobody asked |
| paypal | 1 | live | cut | 1 connection, nobody asked. Verified in [batch 10](#batch-10-2026-11-14): consent on dev, `list_invoices` in the live check |
| typeform | 1 | live | cut | 1 connection, nobody asked |
| grafana | 0 | live | cut | No connections, nobody asked |

Cut apps stay on Pipedream until it's cancelled; those grants end then.

## Batch 1, 2026-11-10

The next apps down the usage list, back from the 11-04 cut. Each got a consent
as connect@ in its test account and a read through the gateway on dev, then
went live. Tool counts as listed that day.

| App | Tools | Read call | Notes |
| --- | ---: | --- | --- |
| apollo | 97 | `apollo_fields_index` | No scope choice at consent |
| cloudflare | 4 | `execute` GET /accounts | Minimal access picked |
| attio | 48 | `list-objects` | Consent fixed to one workspace |
| supabase | 36 | `list_organizations` | Read and write on db and projects, Supabase's choice |
| quo | 37 | `list-contacts` | No scope choice; grants send, call, edit |
| webflow | 38 | `data_sites_tool` list_sites | Only the required "Edit designs" write scope |
| confluence | 19 | `searchConfluence` | Needed `https://connect.dev.macro.com/**` in the test org's MCP domains ([org setup](#org-setup)) |
| sentry | 49 | `find_teams` | Read-only group only |
| monday | 106 | `list_workspaces` | Acts with the user's full permissions |
| apify | 15 | `search-actors` | Only "Full API access" offered |
| typeform | 97 | `workspaces-list_workspaces` | Forms read and write, no choice |
| grafana | 18 | `search_dashboards` | Read access, Dashboards area only |

Still pending: coda (consent works, then `docs.superhuman.com/apis/mcp`
answers `initialize` with HTTP 500 through the gateway), exa (email sign-in
stuck behind a Turnstile the solver's token doesn't clear), pipedrive (its
private app allows one callback, still the old dev host). To retry one, put
it back on dev's `previewApps`.

Skipped, and why: google_slides (its scope would ride Google's Drive review;
batch 2 with Tasks, Meet, and Chat), mailchimp (its server is Mailchimp's
Claude endpoint and its consent says Claude), raindrop (pre-registered DCR
only), canva (no account possible), fathom, highlevel, klaviyo, paypal (signup
stops at a phone number), intercom and square (DCR refused our callback; probe
again), zendesk (per-tenant endpoint unconfirmed). Next after this batch:
Microsoft Teams, OneDrive, and Outlook (71 connections between them, through
Microsoft's Agent 365 servers).

## Batch 2, 2026-11-11

Next down the usage list after batch 1. Each app was tried as connect@ on dev
(user `catalog-check`): consent, then `tools/list` and a read through the
gateway.

| App | Connections | Registration | Result |
| --- | ---: | --- | --- |
| google_slides | 7 | `own_app` | Live. 4 tools; `read_presentation` read a real deck |
| google_classroom | 4 | `own_app` | Live. 17 tools; `list_courses` answered (no courses on the account). It lists create tools though only read scopes are asked |
| google_chat | 3 | `own_app` | Live. 9 tools; `search_conversations` answered (no spaces). Chat API's configuration is filled with interactive features off, so the app is visible to nobody |
| google_tasks | 20 | `own_app`, API connector | Live. Google keeps `tasksmcp.googleapis.com` internal ("not available to this consumer"), so this is Connect's own MCP over the Tasks API (Eric, 2026-11-11: "we can write mcps for googles apis"), `connector = "api"`, Google's tool names. 9 tools; `list_task_lists` read "My Tasks"; a create, complete, and delete round-trip worked |
| google_meet | 4 | `own_app`, API connector | Live. `meetmcp.googleapis.com` is internal too; Connect's own read-only MCP over the Meet REST API. 7 tools; `list_conference_records` answered (connect@ has had no Meet calls) |
| google_forms | 42 | `own_app`, API connector | Live. Google has no Forms MCP server; Connect's own MCP over the Forms API (Eric, 2026-11-11: "we can write mcps for googles apis"). 7 tools: list, get, create, batch update, publish, and read responses. The Forms API can't list forms, so `list_forms` reads Drive metadata (`drive.metadata.readonly`, restricted). Live check on dev 2026-11-11 as connect create, add a question, publish, a response submitted in Forms' UI, then `list_forms`, `get_form`, `list_responses`, `get_response` read it all back; the form was trashed after |
| canva | 3 | `dcr` | Pending, no account. `mcp.canva.com` takes DCR; Google sign-in errors on Canva's side, email sign-up stops at a Canva security block |
| highlevel | 3 | `dcr` | Pending, no account. The trial wants a phone number, then a card |
| klaviyo | 2 | `cimd` | Pending, no account. Google sign-up reached onboarding, which wants a phone number |
| zendesk | 2 | `cimd`, or the account's own client | Live in [batch 8](#batch-8-2026-11-12). Was pending: Zendesk answers "No such client" to Connect's CIMD client on dev and prod (Claude's gets through): an unpublished allowlist, asked 2026-11-11 ([record](../submissions/zendesk.md)). Not waiting on it: each account brings its own OAuth client and External AI connection, entered once by its admin on the connect page (`byo = "required"`, [admin setup](setup/zendesk.md)), 2026-11-12. By hand on macro-10283 a token from such a client lists tools and searches tickets on the connection URL |
| paypal | 1 | `dcr` | Pending. Sign-in for connect@ hits an hCaptcha challenge. Off dev's `previewApps` since 2026-11-13 |

Phone-blocked apps (HighLevel, Klaviyo) get retried once Connect has a number.

Not in this batch, and why:

- Microsoft Teams, OneDrive, Outlook, Outlook Calendar (71 connections): Agent 365
  still issues tokens only from Entra (`login.microsoftonline.com/organizations`),
  no DCR or CIMD, and needs Agent 365 plus Microsoft 365 Copilot licences per user.
  Excluded by Eric 2026-10-30 ([record](../submissions/microsoft.md)); nothing
  changed that.
- Intercom, Square: DCR still refuses our callback, now with the reason:
  "not in the allowlist, reach out to Intercom Customer Support" and "domain not
  in allowlist". Only the vendor can add it.
- Fathom: its Google sign-up wants connect@'s calendar before an account exists,
  and Fathom is a notetaker that joins the meetings on that calendar. Not on
  connect@.
- Mailchimp (Claude-only endpoint), Raindrop (excluded), Coda and Exa (batch 1,
  still pending).
- Google Forms, YouTube: no MCP server (`formsmcp`, `youtubemcp` answer 404).

## Batch 3, 2026-11-11

Next down the usage list after batch 2, past the kept apps and Eric's
exclusions. Each was tried as connect@ on dev (user `macro|connect@macro.com`):
consent, then `tools/list` and a read through the gateway.

| App | Connections | Registration | Result |
| --- | ---: | --- | --- |
| youtube | 32 | `own_app`, API connector | Live. Google runs no YouTube MCP server (`youtube.googleapis.com/mcp` is an HTML error page), so this is Connect's own MCP over the Data v3 and Analytics v2 APIs (Eric, 2026-11-11: "we can write mcps for googles apis"), `connector = "api"`, one app for Pipedream's `youtube_data_api` (27) and `youtube_analytics_api` (5). Scopes `youtube.readonly`, `yt-analytics.readonly`; consent asks which channel. 10 read-only tools; `list_my_channels`, `list_playlist_items` (uploads), `get_videos`, `search` (forMine), `list_playlists`, `query_analytics` (views by day), and `list_analytics_groups` all answered on connect@'s channel |
| google_bigquery | 4 | `own_app` | Live. Google's own MCP server at `bigquery.googleapis.com/mcp`, for Pipedream's `google_cloud`. Scope `bigquery`, the only one its resource metadata lists. 9 tools; `list_dataset_ids` read `bigquery-public-data` |

Passed over on the way down, and why:

- LinkedIn (72): a Macro engineer's.
- Anthropic, OpenAI, Gemini, Cursor, Telegram, Firecrawl: API keys only, no
  OAuth for Connect to own.
- Spotify (52): no MCP server, and Spotify's Web API grants extended quota only
  to organizations past 250k monthly users; a development-mode app serves 25
  named users.
- Microsoft Teams, OneDrive, Outlook, Outlook Calendar, Excel: Agent 365, as in
  batch 2.
- Zoom, Xero, Box: deferred by Eric.
- Pinterest (18), Roblox (4): no MCP server; an API connector waits on Eric
  naming it.
- QuickBooks: Intuit's MCP is limited to Claude and ChatGPT.
- Zoho Mail, CRM, Books: no OAuth MCP; each user builds a key-bearing URL.
- Google Cloud beyond BigQuery: Google runs a server per product (Compute,
  GKE, Logging answer `initialize`); BigQuery is the one with data people
  query. The rest can follow on the same client if anyone asks.

## Batch 4, 2026-11-11

The apps still pending from earlier batches, retried now that Connect has its
own phone number. Each was tried as connect@ on dev (user
`macro|connect@macro.com`): consent, then `tools/list` and a read through the
gateway. HighLevel (card) and PayPal (hCaptcha) were skipped.

| App | Connections | Registration | Result |
| --- | ---: | --- | --- |
| vercel | 5 | `cimd` | Live. Signup passed Vercel's SMS check with Connect's number. Consent through Connect's CIMD client went straight to Vercel's screen, no review wall, after an emailed code; `offline_access` only, permissions fixed by Vercel. 250 tools; `list_teams` answered |
| klaviyo | 2 | `cimd` | Live. Onboarding took Connect's number and Macro's public address. Klaviyo's MCP asks for every scope with no choice; its "prompt intent" telemetry box was unticked. 324 tools; `get_lists` read the account's lists (it needs a `model` argument) |
| pipedrive | 3 | `own_app` | Live. The dev private app's callback moved from `connect-dev.macro.com` to `connect.dev.macro.com`; consent lands on Macro dev's callback, which closes its own tab. The prod private app (callback `connect.macro.com`) changed from draft to live, and its client went into prod's config. Not consented on prod yet. 69 tools; `getStages` answered |
| coda | 4 | `dcr` | Pending. The 500 was ours: Connect reused a DCR client registered with no scopes, and Superhuman caps a token at its client's registered scopes, so tokens had an empty `scp` (fix: DCR clients per scope set, [#194](https://github.com/macro-inc/macro-connect/pull/194); coda asks for `mcp:all`). With that, consent and `whoami` work. Two things are still Superhuman's: the read-only choice on its consent gives an empty-scope token, which its server answers with a 500, and its registration drops the `refresh_token` grant while access tokens last 300 seconds, so a connection needs reauth after five minutes. Not usable until it issues refresh tokens |
| exa | 7 | `cimd` | Pending. Google and email sign-in on `auth.exa.ai` both check a Turnstile token server-side with action `auth_signin` and a `cData`; a 2Captcha token without them is refused ("Turnstile verification failed"). Needs `solveCaptcha` to pass `action` and `data`. The dashboard sits behind a Vercel checkpoint |
| microsoft | 72 | | Placeholder: the overseer's call (Connect's own MCP over Graph on an Entra app) |

## Batch 5, 2026-11-11

Pipedream's usage list has nothing left with a first-party MCP server and an
OAuth client Connect can get, so this batch retried the pending apps where
something had changed. Tried as connect@ on dev (user `macro|connect@macro.com`):
consent, then `tools/list` and a read through the gateway.

| App | Connections | Registration | Result |
| --- | ---: | --- | --- |
| exa | 7 | `cimd` | Live. Exa's sign-in Turnstile checks its action (`auth_signin`) and cData (the callback URL, base64url) server-side; the solver now sends both, and Google sign-in went through. Consent offered one team, connect@'s personal one. 3 tools; `web_search_exa` answered |
| highlevel | 3 | `dcr` | Pending. DCR takes Connect's callback with the refresh grant. The 14-day trial took Connect's phone and card, then its submit stayed disabled with a complete card and no visible challenge (an invisible Turnstile that never rendered). No account |

Not retried, and why:

- Canva: its security block stopped two sign-ups (11-04, 11-10); a third would be
  a repeat after a refusal.
- PayPal: hCaptcha on sign-in, which the solver doesn't take.
- Mailchimp: still Claude- and ChatGPT-only (`ai-inc.mailchimp.com` answers 403
  off the Claude path; its OAuth issuer is `mc-chatgpt-mcp`).
- Fathom: a notetaker on connect@'s calendar, as in batch 2.
- Coda: waiting on the vendor (refresh tokens). Zendesk: its CIMD allowlist is
  still asked for, but accounts bring their own client meanwhile.
- Everything else on the list is in batch 3's "passed over", deferred, or
  dropped.

## Batch 6, 2026-11-12

HighLevel, through its free Marketplace developer test agency instead of the
trial that wanted a card. Consent as connect@ on dev (user
`macro|connect@macro.com`), then `tools/list` and a read through the gateway.

| App | Connections | Registration | Result |
| --- | ---: | --- | --- |
| highlevel | 3 | `dcr` | Live. HighLevel lists 154 scopes, and its sub-account chooser refuses eight of them ("Invalid scope(s)": `emails/templates.*`, `emails/campaigns.*`, `emails/stats.readonly`, `files.readonly`, `socialplanner/comments.*`), so with no list the consent died there; the registry now asks for the other 146. Consent needs a sub-account: an agency without one shows "No Data". 36 tools; `locations_get-location` answered |

## Batch 7, 2026-11-12

Coda, once Superhuman turned out to issue refresh tokens after all. Consent as
connect@ on dev (user `macro|connect@macro.com`), then a read, then another
past the access token's 300 seconds.

| App | Connections | Registration | Result |
| --- | ---: | --- | --- |
| coda | 4 | `dcr` | Live. Superhuman's registration answers `grant_types: ["authorization_code"]` whatever is asked, and its metadata lists neither the refresh grant nor `offline_access`, but asking for `offline_access` returns a refresh token (180 days, rotating). The registry asks for `mcp:all offline_access`; Connect never read the registration's `grant_types`, and the mock now strips them as Superhuman does. Consent: Limited access to the test workspace, Read and write (Read-only still gives an empty-scope token its server answers with a 500). 38 tools; `whoami` answered, and again after a refresh |

## Batch 8, 2026-11-12

Zendesk, without waiting on its CIMD allowlist: the account brings its own
OAuth client and External AI connection ([admin setup](setup/zendesk.md),
[record](../submissions/zendesk.md)). On dev, connect@ as the admin of
macro-10283 entered the subdomain, the connection URL, and the client on the
connect page and consented (user `macro|connect@macro.com`).

| App | Connections | Registration | Result |
| --- | ---: | --- | --- |
| zendesk | 2 | `cimd`, refused; the account's own client (`byo = "required"`) | Live. Zendesk's consent shows the client's own name and grants `read`, `tickets:read`, `tickets:write`, `users:read`, `hc:read`, `account_settings:read` for `read write`. 12 tools through the gateway (`headless-mcp`: the ones the connection's admin picked, plus `check_execution` and `resolve_tool_schema`); `C_zendesk-public-api_list_search_results` for `type:ticket` returned the account's one ticket. A second user of the same customer who enters the subdomain goes straight to Zendesk's consent on the account's client; another subdomain gets the admin form. Access tokens last 30 minutes; at expiry the export moved the expiry on (a refresh with the account's client) and the same search answered again |

Zendesk's allowlist is still asked for. When it lands, `byo` becomes
`optional` and accounts connect without an admin.

## HubSpot, 2026-11-14

Live on dev and prod: HubSpot's own MCP (`mcp.hubspot.com`) through Connect's
MCP connector app 61828968 in developer portal 248005984 (`own_app`; its
client in `ownAppCredentials.hubspot`). Live check on dev: a real consent as
connect@ into portal 248005984, 30 tools, `get_user_details` ok; refresh not
seen yet (tokens last 30 minutes). Until HubSpot verifies the connector, its
consent says "unverified app" and makes the user type "I accept the risk".
The View-only scope preset failed to install (it names `marketing.aeo.read`);
None and individual scopes are what users should pick until that's understood.

## Batch 9, 2026-11-13

Every app not live that batch 3 passed over, the wanted list, and the
vendor-pending entries, rechecked for a first-party path that appeared since
the last look: protected resource and authorization server metadata, a DCR
registration with dev's callback, an authorize with Connect's CIMD client, and
a search for vendor launches. Not rechecked: Zoom, Xero, Box (deferred by
Eric), Google Ads (dropped), Netlify (its reCAPTCHA, [record](../submissions/netlify.md)).
No app went live. One new first-party server turned up, Float's, and it
refuses Connect's callback until Float allowlists it.

| App | Connections | Result, 2026-11-13 |
| --- | ---: | --- |
| float | 0 | Pending, waiting on Float. New: `mcp.float.com/mcp` is Float's own server (beta, read-only, Account Owners and Admins). DCR and CIMD both offered, but `/authorize` checks redirect URIs against an allowlist: Connect's dev and prod callbacks get "does not match allowed patterns" (localhost, ChatGPT, vscode.dev pass). Float asks providers to write in; asked support at float.com the same day ([record](../submissions/float.md)). Pending entry added; no account until the allowlist lands |
| hubspot | 42 | Waiting. Metadata still has no DCR or CIMD; the account signup's reCAPTCHA Enterprise is still a widget the solver doesn't take ([record](../submissions/hubspot.md)) |
| figma | 38 | Waiting on Figma. Its MCP registration endpoint answers 403 to our client; no reply to the form ([record](../submissions/figma.md)) |
| asana | 29 | Waiting on Eric: whether connect@ joins Macro's own Asana organization, where Asana puts every macro.com address ([record](../submissions/asana.md)) |
| discord | 13 | Waiting on Discord Support's answer to the 11-11 question; no DCR ([record](../submissions/discord.md)) |
| shopify | 7 | Waiting. `setup.shopify.com` still answers `unauthorized_client` to Connect's CIMD client; no way to apply found |
| meta_ads | 0 | Waiting on Eric to finish the Facebook signup ([record](../submissions/meta.md)) |
| dialpad | 0 | Approved client; the consent waits on a Dialpad user outside Macro's office ([record](../submissions/dialpad.md)) |
| canva | 3 | DCR takes Connect's callback; still no account (Canva's security block, twice) |
| paypal | 1 | DCR takes Connect's callback; sign-in still hits an hCaptcha the solver doesn't take |
| fathom | 3 | DCR takes Connect's callback; the account still needs connect@'s calendar for a notetaker |
| intercom | 2 | DCR still refuses the callback: "not in the allowlist, reach out to Intercom Customer Support" |
| square | 2 | DCR still refuses the callback: "domain not in allowlist" |
| mailchimp | 5 | Still Claude and ChatGPT only (`ai-inc.mailchimp.com` 403, issuer `mc-chatgpt-mcp`) |
| raindrop | 5 | Excluded since the cut |
| spotify | 52 | Still waiting. A Spotify-hosted pilot server exists (`mcp-gateway-external-pilot.spotify.net`), but it takes tokens from `accounts.spotify.com` with no DCR or CIMD, so it needs Connect's own Spotify app, and development-mode apps serve 25 named users; extended quota stays closed below 250k monthly users |
| pinterest | 18 | Still waiting. Pinterest announced its own MCP server (`api.pinterest.com/mcp`), not launched: its developer page has a waitlist and the endpoint answers a bare 401 with no OAuth metadata |
| linkedin | 72 | A Macro engineer's. No server at `mcp.linkedin.com` |
| quickbooks | 15 | Still Claude and ChatGPT only: `mcp.api.intuit.com` and `ai-inc.quickbooks.intuit.com` answer 403 |
| zoho | | Unchanged: Zoho Mail and CRM MCP URLs are built per user in Zoho's console and carry a key |
| microsoft | 72 | Unchanged: Agent 365 takes tokens only from Entra (`login.microsoftonline.com/organizations`), no DCR or CIMD |
| roblox | 4 | No MCP server |
| frank | 0 | No first-party MCP found |
| Anthropic, OpenAI, Gemini, Cursor, Telegram, Firecrawl | | API keys only, as in batch 3 |
| Google Cloud beyond BigQuery | | Servers exist; still nobody asked |

## Batch 10, 2026-11-14

The apps that stopped for want of an account or a consent, retried now that
Connect has its own phone line and `solveCaptcha` takes reCAPTCHA v2
Enterprise. Tried as connect@ on dev (user `macro|connect@macro.com`):
consent, then `tools/list` and a read through the gateway.

| App | Connections | Registration | Result |
| --- | ---: | --- | --- |
| paypal | 1 | `dcr` | Live. No account existed after all (password recovery: "Check your info"). The web signup took connect@, Connect's number (SMS code), a password, and Eric Hayes at Macro's public address; no CAPTCHA, card, or business details. Sign-in from the consent page passed without the hCaptcha this time. Consent is PayPal's own "Log in with PayPal" screen for "PayPal MCP Server": profile and address, invoicing, transaction search, disputes. 5 tools; `list_invoices` answered, and again after a refresh. Access tokens last an hour |
| klaviyo | 2 | `cimd` | Already live since [batch 4](#batch-4-2026-11-11). Live check again: `get_lists` ok, token refreshed |
| highlevel | 3 | `dcr` | Already live since [batch 6](#batch-6-2026-11-12). Live check again: `locations_get-location` ok, token refreshed |
| canva | 3 | `dcr` | Pending. No phone route: Canva's sign-up offers Google, Facebook, email, Apple, Microsoft, ChatGPT, Clever, and work email, none by phone. Google as connect@ ("signing back in to Canva") ended on Canva's side again, "There's an issue on our end", error code a5a51b631afa0afc. Email still meets its security block (batches 1 and 2). No account |
| intercom | 2 | `dcr` | Pending. DCR still refuses both callbacks: "not in the allowlist, reach out to Intercom Customer Support" |
| square | 2 | `dcr` | Pending. DCR still refuses both callbacks: "domain not in allowlist" |
| fathom | 3 | `dcr` | Not listed. Sign-up is Google or Microsoft only, and both ask for calendar read before an account exists (`calendar.events.readonly`, `Calendars.Read`); Fathom is a notetaker that joins the meetings on that calendar. Not done on connect@ |
| netlify | 11 | `dcr` | Still blocked on re-consent. One try on dev from a fresh connect session: Authorize loads reCAPTCHA Enterprise, goes disabled after the click, and never redirects. Not solved: it's a consent page, and the solver is for sign-ups. Asked Netlify support the same day ([record](../submissions/netlify.md)) |

## Batch 11, 2026-11-14

The end of the list. Every one of the 89 rows in Pipedream's usage list
([`research/vendor-auth.csv`](research/vendor-auth.csv)) is now live, or
excluded or deferred by Eric (Microsoft's Agent 365 apps, Zoom, Xero, Box,
Google Ads), or API-key only (Anthropic, OpenAI, Gemini, Cursor, Telegram,
Firecrawl, Zoho), or waiting on a vendor gate recorded in batches 9 and 10.
No app was attempted, and none went live: there was nothing left to sign up
for. The waits were probed again the same day, with no change:

| App | Connections | Result, 2026-11-14 |
| --- | ---: | --- |
| pinterest | 18 | `api.pinterest.com/mcp` still a bare 401, no protected resource metadata |
| mailchimp | 5 | `ai-inc.mailchimp.com/mcp` still 403 off the Claude and ChatGPT path |
| quickbooks | 15 | `mcp.api.intuit.com/mcp` still 403 |
| zoho | | No server at `mcp.zoho.com`; per-user key URLs as before |
| spotify, roblox | 52, 4 | No server |

Probed again 2026-11-22 (unauthenticated metadata and 401 checks only), no
gate open: Pinterest's `api.pinterest.com/mcp` still a bare 401 with no
protected resource metadata (404 at both well-known paths); Mailchimp's
`ai-inc.mailchimp.com/mcp` still 403, its metadata still the ChatGPT issuer
`mc-chatgpt-mcp`; Intuit's `mcp.api.intuit.com` and `ai-inc.quickbooks.intuit.com`
still 403; `mcp.zoho.com` still answers `INVALID_URL_PATTERN`; Spotify's pilot
gateway still takes only `accounts.spotify.com` tokens, whose metadata offers no
DCR or CIMD; Shopify's `setup.shopify.com/oauth/authorize` still answers
`unauthorized_client` to Connect's CIMD client.

Not retried, by the batch 10 record: Canva, Intercom, Square, Fathom, Netlify.
Waiting on a reply: Figma, Float, Discord, Zendesk's sponsored account; Asana
on Eric. From here a new app comes from a vendor opening a gate, a named ask,
or Eric naming an API connector, not from this list.

## Google Tasks and Forms, 2026-11-16

Both are live as API connectors since batch 2. Probed again to see whether
Google's own server could replace either:

| App | Result, 2026-11-16 |
| --- | --- |
| google_tasks | Unchanged. `tasksmcp.googleapis.com/mcp/v1` with connect@'s dev grant (`tasks` scope): `initialize` 200, `tools/list` names the same 9 tools under an HTTP 403, and `tools/call list_task_lists` fails with "Tasks MCP API has not been used in project 396415055930 before or it is disabled". Tasks is still absent from Google's [supported products](https://docs.cloud.google.com/mcp/supported-products). Stays an API connector |
| google_forms | Unchanged. `formsmcp.googleapis.com/mcp/v1` answers 404 and Forms isn't on the supported products list. Stays an API connector |

## Float, 2026-12-02

Float allowlisted Connect's dev and prod callbacks (support thread, 2026-12-02),
so `/authorize` now redirects to Float's login instead of answering 400. On
dev's `previewApps`, consent as connect@ (Account Owner on `macro.float.com`),
then a read through the gateway, then live.

| App | Tools | Read call | Notes |
| --- | ---: | --- | --- |
| float | 19 | `get_people_list` | CIMD client, scope `basic`; one Allow screen, no scope choice; every tool read-only and needs `user_intent` and `chat_note`. No revocation endpoint. Refresh not yet seen |

## Recruit CRM, 2026-12-02

Asked for by a paying Macro customer: Macro's Recruit CRM on Pipedream is an
API key with three write actions and no reads. Recruit CRM's own MCP,
`https://agent.recruitcrm.io/mcp` (the server behind its ChatGPT app), takes
open DCR (a confidential `client_secret_basic` client: its metadata lists no
`none`) and also advertises CIMD; scopes `openid profile mcp:tools
offline_access`. `/authorize` with dev's callback redirects to its login, so
no callback allowlist. Its metadata claims
`tls_client_certificate_bound_access_tokens: true`; whether a token without a
client certificate is refused is unknown until a real consent.

Gates, from its [MCP article](https://help.recruitcrm.io/en/articles/14485570-recruit-crm-mcp-model-context-protocol):
MCP is on the Pro, Business and Enterprise plans only, and per role (Admin
Settings, User, Roles & Permissions: Read Only or Read & Write). On Pro only
Account Owners and Admins can connect; anyone else gets permission denied at
consent. No deletes at any level.

Pending, on dev's `previewApps`. No test account: the trial form stops at a
math CAPTCHA the signup tooling doesn't solve. Support never answered the
2026-12-02 email; on 2026-12-04 its live chat said it doesn't create accounts
and that MCP isn't on the free trial at all, only on a paid seat (Pro, $95 per
user per month, monthly billing). So going live takes a signup past that
CAPTCHA plus one paid Pro month. The partner form on its integrations page
doesn't load. Observations are on
branch `feat/recruitcrm-live`; the live PR adds the profile, a `READ_TOOLS`
search, and the conformance row after a consent and a read on dev.

## Autodesk, 2026-12-02

Eric named Autodesk on 2026-12-02: "an API and an MCP on the connect side".
Two entries, because Fusion's MCP and Autodesk Platform Services (APS) sign
in at different authorization servers and Connect exports one token per app
id ([decision](decisions.md)). Both pending; the
[record](../submissions/autodesk.md) has the gates.

| App | Kind | Gate | Notes |
| --- | --- | --- | --- |
| autodesk | API connector, `own_app` | Previewed on dev with Connect's APS app "Macro Connect" (credentials on dev and prod, 2026-12-05); the dev consent as connect@ stops at an hCaptcha on Autodesk's sign-in | Six read tools over APS: `list_hubs`, `list_projects`, `list_folder_contents`, `get_item`, `get_download_url` (a signed OSS URL for 10 minutes), `download_file` (up to 10 MB, base64). Scope `data:read`; the token endpoint takes the secret in the form. Access tokens last 60 minutes; refresh tokens 15 days, single-use, rotated on every refresh. Refreshes of one grant are serialized (`lock_grant`'s row lock, the refresh in its own task), so a rotated token is never lost to a second refresh. `refresh_token_expires_in` applies only to MCP OAuth, so a grant nobody uses for 15 days dies |
| autodesk_fusion | Vendor MCP, `cimd` | `/mcpauth/v1/authorize` answers 403 AUTH-001 "The client_id specified does not have access to the api product" for Connect's dev and prod CIMD clients; Claude's CIMD URL gets Autodesk's login | Scopes `mcp:read offline_access`; RFC 7009 revoke at `/mcpauth/v1/revoke`. [MCP 401](https://developer.api.autodesk.com/fusion/mcp) · [PRM 200](https://developer.api.autodesk.com/.well-known/oauth-protected-resource/fusion/mcp) · [AS 200](https://developer.api.autodesk.com/.well-known/oauth-authorization-server/mcpauth) |

`autodesk` has a vendor profile and observations recorded from the vendor with
`connect/tooling/calibrate.sh` (2026-12-03); `autodesk_fusion` has observations only.
The vendor mock serves the `autodesk` connector's reads in its API-connector
mode.

## HighLevel, 2026-12-04

HighLevel's MCP server takes only ChatGPT, Claude, Cursor and Muse
([record](../submissions/highlevel.md)), so Eric named HighLevel an API
connector: Connect serves its MCP over HighLevel's REST API (API v2), on
Connect's own Marketplace app "Macro Connect" (public, Sub-Account target).
Consent is HighLevel's chooser; an agency user's gives a Company token, which
the connector trades for a sub-account's Location token
(`/oauth/locationToken`), and a sub-account user's gives a Location token.
Tools take an optional `location_id`; an agency's connection needs one, from
`list_locations`.

| App | Tools | Read call | Notes |
| --- | ---: | --- | --- |
| highlevel | 17 | `list_locations` | Pending, `own_app`, API connector. Contacts, conversations and messages, calendars and appointments, opportunities, users. Refresh tokens rotate (single use); no revocation endpoint. 2026-12-04 live check on dev: PASS, 17 tools, `list_locations` and the API read ok, refresh not yet seen; consent into "Macro Connect Test" through `marketplace.gohighlevel.com/oauth/chooselocation` with `version_id`, since the app is a draft. Live once HighLevel publishes the app |

## Wispr Flow, 2026-12-04

Asked for by name in Macro (Engineers, 2026-12-04). Wispr Flow runs its own
remote MCP at `api.wisprflow.ai/connect/mcp`, over its own OAuth at
`mcp-auth.wisprflow.com` (the same authorization-server family as Granola's),
which advertises CIMD and DCR with public clients. Connect dev's CIMD client
gets a 302 to Wispr's login on `/authorize`, so no client allowlist. The
account needs Notetaker and MCP access; free plans after the trial reach 30
days of history. Live the same day after a consent as connect@ on dev and a read through the gateway.

| App | Tools | Read call | Notes |
| --- | ---: | --- | --- |
| wispr_flow | 25 | `search_meetings` | Live, `cimd`, scopes `openid offline_access`. 16 read tools, 9 that write (meeting notes, folders). Probe 2026-12-04 with a throwaway DCR client on a web-only account (no desktop app): consent, `search_meetings`, `list_folders` and `search_scratchpad_notes` answered; access tokens last 86400 s, refresh tokens rotate; the probe grant was revoked. Dev consent 2026-12-04: one "Allow access" screen (Google account chooser every time, so no silent account switch); the first Allow showed Wispr's own "Server Error", a fresh session then connected without asking again. Live check: `PASS wispr_flow: 25 tools, search_meetings ok`. Prod consented 2026-12-05 06:06Z under Connect Check, one Allow, no error; prod live check: `PASS wispr_flow: token not due, 25 tools, search_meetings ok`. [MCP 401](https://api.wisprflow.ai/connect/mcp) · [PRM 200](https://api.wisprflow.ai/.well-known/oauth-protected-resource) · [AS 200](https://mcp-auth.wisprflow.com/.well-known/oauth-authorization-server) · [docs](https://docs.wisprflow.ai/articles/9551372685-connect-an-mcp-client-to-wispr-flow-remote-mcp-server) |

## Wanted, not in the catalog

Next work, in order. Apps with a first-party path first.

| App | Connections | Who wants it | Path |
| --- | ---: | --- | --- |
| Zoom | 28 | Pipedream users | Own app and Marketplace review; deferred by Eric |
| Xero | 15 | A Macro admin's customers | Own app and App Certification; deferred by Eric |
| QuickBooks | 15 | A customer of a Macro admin's wants invoices tracked | Intuit's hosted MCP is limited to Claude and ChatGPT; wait |
| Spotify | 52 | Pipedream users | No MCP; Web API extended quota closed below 250k monthly users; wait |
| Pinterest | 18 | Pipedream users | Pinterest's own MCP announced, not launched (batch 9); wait |
| LinkedIn | 72 | Pipedream users, a Macro engineer | No first-party MCP; wait |
| Frank | 0 | A Macro admin's customers | No first-party MCP found; wait |

## What belongs

An app enters the catalog when the vendor runs its own remote MCP server and
Macro Connect can obtain an OAuth client for it (`cimd`, `dcr`, or an approved
`own_app`). API-key-only vendors enter only when the vendor offers no OAuth at
all. Servers built on a vendor's API enter only as API connectors Connect runs
itself, on Eric's word, labelled `connector = "api"`: Google Drive, because
Google's Drive MCP server can't reach users outside Macro, and Google Tasks
and Meet, whose MCP services Google keeps internal, Google Forms and
YouTube, which have no MCP server, Slack, whose MCP server refuses apps
off its Marketplace, which counts only installs of Connect's own app
(a Macro engineer and Eric, 2026-11-11), Autodesk, whose files Macro's Fusion import
reads through Autodesk Platform Services, beside Fusion's own MCP (Eric,
2026-12-02), and HighLevel, whose MCP server takes only ChatGPT, Claude,
Cursor and Muse (Eric, 2026-12-04). Third-party wrappers never enter.

Which apps, in what order: Pipedream's usage list
([`research/vendor-auth.csv`](research/vendor-auth.csv)), top down, past the
apps kept on 2026-11-04 (Eric, 2026-11-10: "start building way more OAuth
apps", but no "slop untested" ones). The 11-04 bar of 10 connections or a
named ask is lifted; the first-party rule above isn't. An app that was cut
comes back from git history.

An app is `status = "pending"` until a real consent and a real data read
through the gateway on dev, as connect@ in its test account
([test accounts](test-accounts.md)). Then it's `live`, everywhere. To consent
to a pending app on dev, add its id to the dev stack's `previewApps` config:
that deployment serves it as live (`CONNECT_PREVIEW_APPS`), and prod never
sees it. An `own_app` still in review stays pending the same way. A live app
nobody can consent to any more goes back to pending, record and connector
kept, until a consent works again (HighLevel, 2026-12-04).

A live app that asks Google for any scope must be disclosed in the privacy
policy (`crates/connect_site/pages/privacy.html`): one bullet saying what
that access reaches, with `data-app` set to the app's id and `data-scopes` to
the exact scopes the sentence covers. The test
`privacy_policy_discloses_every_google_app_in_the_catalog` fails when a Google
app goes live, leaves, or changes its scopes without that bullet changing too.
Bump the policy's effective date with it.

## `app.toml`

```toml
id = "notion"                       # stable; matches the directory name
name = "Notion"
description = "Search, read, and edit pages and databases."
access = ["mcp"]                    # ["mcp"] or ["mcp", "api"]
connector = "vendor_mcp"            # vendor_mcp (default) | api
mcp_url = "https://mcp.notion.com/mcp"
client_registration = "cimd"        # cimd | dcr | own_app | api_key
customer_app = false                # true: connect takes the user's own vendor app (Slack until 2026-11-11; none now)
scopes = []                         # only when the server needs explicit scopes
authorize_params = {}               # optional extra authorize URL query parameters
revocation_url = ""                 # optional; where disconnect revokes the grant
revocation = "token"                # token (default) | slack | rfc7009 | meta | bearer | json_basic | github
revokes = "token"                   # token | grant; required with revocation_url
consent_revokes = "client_grants"   # optional: client_grants | unverified_client_grants
refresh_token_expires_in = 604800   # optional; seconds a rolling refresh token lasts, when the vendor doesn't say
pipedream_app_slugs = ["notion"]    # Pipedream apps this replaces, for migration
status = "live"                     # live | pending
probed = 2026-10-31                 # last probe date; see probing.md

[org_setup]                         # optional; see below
summary = "An admin has to allow Macro Connect once."
steps = ["Open Settings, then MCP.", "Add the URL below."]
settings_url = "https://vendor.example/settings"
required = true                     # connecting fails until it's done
allowlist = "callback"              # callback | host; omit if no URL is added

[tenant]                            # optional; see below
label = "Zendesk subdomain"
help = "The first part of your Zendesk address: for yourcompany.zendesk.com, enter yourcompany."
byo = "required"                    # optional: required | optional; see below
choices = []                        # optional: [{ value, label, settings_url }]; see below
legacy = ""                         # optional, with choices; see below

superseded_by = "datadog"           # optional, top level; see below
```

Field rules:

- `description`: one line, what the agent can do once connected, written from
  the server's own `tools/list` (many servers list tools before sign-in).
  Plain verbs, no marketing.
- `access`: the catalog shows `MCP` or `MCP + API` from this. It says what
  the app can do, not what one user's connection can: every listed connection
  (`/v1/users/{id}/connections`, `/v1/connections`, `/v1/users`) carries its
  own `access`, `["mcp"]` or `["mcp", "api"]`, read from the stored grants the
  way token export reads them (`connection_access` in `domain/oauth.rs`). A
  connection without `api` there exports 409 `needs_reauth`: Granola connected
  without its key, an `[api]` app whose API consent didn't finish, or a
  `serves_mcp` grant missing a scope. Clients decide "API" from the
  connection's `access` and `status`, never from the catalog's
  (`Connection::serves_api` in `connect_client`).
- `connector`: who serves the MCP. `vendor_mcp` forwards to the vendor's server.
  `api` is Connect's own server over the vendor's regular API, in
  `crates/connect_api_connectors/src/domain/`: no `mcp_url`, `access = ["mcp",
  "api"]`, and an `[api]` flow with `serves_mcp = true`. Customers get the same
  gateway URL, plus the API through token export. The API and the catalog page
  both say which kind it is. Grants made before an app became an API connector
  get `needs_reauth`.
- `oauth_client`: the public catalog labels `own_app` as `managed_oauth_app`
  ("Managed OAuth app") and both `cimd` and `dcr` as `dcr` ("DCR"). The
  field is omitted for `api_key` entries.
- `mcp_url`: exactly the `resource` in the vendor's protected resource
  metadata, trailing slash included: discovery rejects any mismatch (HighLevel
  publishes `.../mcp/`).
- `tenant`: for a vendor whose MCP server lives at each account's own address
  (Zendesk: `https://<subdomain>.zendesk.com/mcp`, with its own authorization
  server). `mcp_url` holds `{tenant}` where the account goes. The connect page
  asks for it before the vendor (the whole address works too), stores it per
  customer, user, and app (`connection_tenants`), and offers it again on
  reconnect; discovery, consent, refresh, and the gateway all use the filled-in
  URL. The session API doesn't change.
- `tenant.choices`: the values the tenant takes, picked from a list instead of
  typed: Datadog's sites (`mcp_url = "https://mcp.{tenant}/v1/mcp"`, values
  `datadoghq.com`, `us5.datadoghq.com`, `datadoghq.eu`, ...). The connect page
  shows a select with nothing chosen, and takes only a listed `value`. Each
  choice's optional `settings_url` replaces `[org_setup]`'s on the connect page
  for that choice. After the choice, a required `[org_setup]` shows before the
  vendor (a typed tenant goes straight on, or to `byo`'s page, which stands in
  for it). Not with `byo`.
- `tenant.legacy`: the choice a connection with no tenant stored is on: one
  made before the app asked. Datadog's is US1, which the app meant until
  2026-12-04. Without it such a connection has no server (the gateway answers
  404).
- `superseded_by`: the app that replaced this one. Listings (`GET
  /v1/catalog`, any `status`, and the catalog page) leave it out;
  `/v1/catalog/{id}`, connect sessions, refresh and the gateway still serve it,
  so existing connections keep working. The successor must be live and reach
  this app's `mcp_url` through one of its tenant choices. `datadog_us5` since
  2026-12-04.
- `tenant.byo`: the account brings its own OAuth client and MCP connection,
  which its admin makes at the vendor (Zendesk's External AI "Bring your own
  provider"; [admin setup](setup/zendesk.md)). `required` when the vendor
  refuses Connect's own client: after the subdomain, the connect page shows
  the admin's steps (the app's `[org_setup]`, which `byo` needs) and takes the
  connection URL, client identifier, and secret. `optional` when Connect's
  client works too: the page asks only when the admin chooses to. The URL must
  be the tenant's `mcp_url` plus one id segment, because the user's token is
  sent there. What an admin enters is held with that connect session
  (`tenant_client_setups`) and becomes the account's (`tenant_clients`, per
  customer, app, tenant, and client; secret sealed) only when a consent through
  it succeeds, so typing someone's subdomain can't take over or break their
  account. Everyone else on the account then connects with the subdomain alone.
  Grants made this way are `customer_app` grants; each connection records the
  URL its grant was made for (`connection_tenants.mcp_url`). With no stored
  client and no `required`, the app's own `client_registration` runs as before.
- `api`: the vendor's regular OAuth flow through Connect's own app, for calling
  its API; `access` then includes `api`, and credentials follow the `own_app`
  rule. `serves_mcp = true` when the MCP server takes that token too (Linear).
  Without it the connect flow runs the MCP consent, then this one (Notion, Jira).
  Its fields: `authorization_url`, `token_url`, `scopes`; `scope_separator`
  (default a space; Linear and Slack a comma); `scope_param`, the authorize
  URL parameter `scopes` go in (default `scope`; Slack `user_scope`, keeping
  `scope` for its bot's, set in `authorize_params`); `authorize_params`;
  `token_request` (`form_post`, `json_post`, `json_basic`); `token_response`,
  how the token endpoint answers a code: `standard` (default, the grant at
  the top level) or `slack_v2`, Slack's combined install, whose user grant is
  under `authed_user` and becomes the connection's grant, while the top
  level's workspace bot token, team id and the user's Slack id are stored
  beside it (`slack_bots`, sealed like grants) for the user's App Home; and
  `serves_mcp`.
- `api_key`: the vendor's API takes only a key the user creates, never an
  OAuth token, while its MCP takes OAuth (Granola). `access` is `["mcp",
  "api"]`, there is no `api` flow, and the catalog's `api_auth` says
  `api_key` (otherwise `oauth`). The connect page asks for the key before the
  MCP consent (`label`, `help`, a link to `settings_url`), refuses one without
  the `prefix`, and checks it with a GET to `check_url` (2xx accepts, 401/403
  refuses). It is sealed on the connect session and becomes the connection's
  only when the consent succeeds, kept as the hidden `<app>:api` row; the token
  export returns it with no expiry, and a connection without one exports 409.
  Disconnect deletes it and never sends it to a revocation endpoint.
- `scopes`: Linear needs `["read", "write"]`: with no scope requested it
  records the approval as empty but grants write, and the flow fails after the
  user approves. Airtable needs its scopes listed too: with none it grants read
  only, and its write tools list, then fail. After a real consent, check the
  grant's scopes against the description and call one write tool.
- `authorize_params`: optional; appended to the vendor authorize URL. Google
  returns a refresh token only with
  `{ access_type = "offline", prompt = "consent" }`.
- `revocation_url`: optional; the endpoint disconnect calls to revoke the
  user's grant at the vendor, the way `revocation` says. Take it from the
  authorization server's RFC 8414 `revocation_endpoint` where it has one; every
  live app whose vendor offers one lists it. Disconnect skips it while the
  same user has another live connection on the same OAuth client.
- `revokes`: what one call to `revocation_url` kills, required with it (and
  in `[api]` with its own `revocation_url`), with the evidence in a comment
  above it: the vendor's docs, its server's code, or "undocumented" and what
  is assumed.
  - `token`: the token sent and its own consent's chain; another consent by
    the same vendor user keeps its tokens.
  - `grant`: the vendor user's whole grant to Connect's app (Google: every
    client in the Cloud project; Slack: one shared token per Slack user, app
    and workspace; Meta; Pipedrive's refresh token). Disconnect skips it while
    any live connection, any customer or Connect user, of an app revoking at
    the same `revocation_url` is the same vendor user, or one Connect can't
    tell. Connect knows the vendor user from the consent's answer: an OpenID
    `sub` (so Google apps ask for `openid`) or Slack's `team:user`, kept only
    as a SHA-256 digest in `connections.vendor_account`. Dev and prod are
    separate databases and share most of these apps, so neither sees the
    other's connections: dev (Pulumi `wholeGrantsSharedWith: prod`,
    `CONNECT_WHOLE_GRANTS_SHARED_WITH`) never sends a `grant` revoke, and a
    prod disconnect can still end the same account's dev connections (see
    connect/docs/test-accounts.md). Every revoke a disconnect leaves out is logged
    with why ("vendor grant left in place at disconnect"). Google, live
    2026-11-18 (OAuth Playground's client, so no Connect grant was touched):
    two consents by one account gave two refresh tokens, and revoking one
    ended the other (its access token failed tokeninfo, its refresh got
    `invalid_grant`).
- `consent_revokes`: optional; what the vendor's server does to a user's older
  grants when the same user consents again, with the evidence in a comment
  above it. Absent: it leaves them (say why when the server looks like one
  that wouldn't, as Notion's does). Only for `cimd` and `dcr` apps.
  - `client_grants`: shown by the server's code or a live test: a new consent
    revokes every older grant the same vendor user gave the same OAuth client
    (CIMD: same client and redirect URI). Cloudflare's workers-oauth-provider
    does this by default (`revokeExistingGrants`); Cloudflare's own MCP keeps
    the default (its code, and live 2026-11-18), and Webflow's does (live).
  - `unverified_client_grants`: the server carries workers-oauth-provider's
    fingerprint (its token URL is its revocation URL, and an unknown client
    gets `"Client not found"`), but nothing shows whether it keeps the
    default. Notion and Quo have the fingerprint and keep concurrent grants
    (live, 2026-11-18); Sentry turns the default off in its code.

  Either way each customer gets its own OAuth client at that vendor: CIMD
  `/v1/oauth/clients/<partition>/client-metadata.json`, DCR a registration
  whose redirect is `/v1/oauth/callback/<partition>`, the partition a digest
  of the customer id. So one customer's consent can never end another
  customer's grant, and dev and prod never share a client anyway (different
  hosts). Two Connect users of one customer on the same vendor account still
  share the client: for `client_grants` apps Connect learns the vendor user
  from the token (workers-oauth-provider's tokens are `userId:grantId:secret`,
  kept only as a digest in `connections.vendor_account`) and moves the older
  connection to needs_reauth with `reauthReason: "replaced_by_new_consent"`.
  Connections made before 2026-11-18 keep the shared client.
- `refresh_token_expires_in`: optional; how long, in seconds, a refresh token
  from the MCP server's OAuth lasts when its token answers don't say, for a
  server that issues a new one on every refresh, with the evidence in a
  comment above it. Connect stores each grant's `refresh_by` (`grants`
  table): two days before its refresh token ends, or halfway through a
  lifetime under four days. Each API task sweeps every minute and
  refreshes grants past it, so a grant nobody uses doesn't die with its
  refresh token; a call past it refreshes too. A vendor's own
  `refresh_token_expires_in` (or Keycloak's `refresh_expires_in`) in a token
  answer wins. A refresh that keeps the old refresh token sets none, since
  refreshing early can't move a fixed end. At least 60; only for apps with
  an `mcp_url`. Netlify: 604800 (seven days).
- `revocation`: how `revocation_url` is called; anything but `token` needs a
  `revocation_url`. The token sent is the refresh token when the grant has one,
  else the access token, except where noted. No token ever goes in a URL.
  - `token` (default): a form POST of `token`, no client authentication; any
    2xx succeeds. Google's.
  - `rfc7009`: a form POST of `token` and `token_type_hint`, authenticated as
    the grant's OAuth client: HTTP Basic (both halves form-encoded, RFC 6749
    2.3.1) when the client has a secret, else `client_id` in the form. A grant
    whose client is unknown is not revoked.
  - `slack`: as `token`, at `auth.revoke`; succeeds only when the JSON answer
    has `ok: true`.
  - `meta`: a DELETE of Graph's `/me/permissions` with the access token as a
    bearer token.
  - `bearer`: a POST with the access token as a bearer token and no body
    (Dropbox's `/2/auth/token/revoke`, Linear's `/oauth/revoke`).
  - `json_basic`: a JSON POST of `{"token": <access token>}` with HTTP Basic of
    the client id and secret (Notion's API).
- `[api]` may carry its own `revocation_url` and `revocation` for the grant its
  flow makes, when the API's OAuth server isn't the MCP server's (Notion). An
  `[api]` without them revokes its grant at the app's `revocation_url`.
  - `github`: a DELETE of `https://api.github.com/applications/{client_id}/token`
    (one token; `/grant` would end every consent of that GitHub user),
    with HTTP Basic of Connect's client id and secret and a JSON
    `access_token`. The URL holds the literal `{client_id}`, which the grant's
    client fills; only this style may hold it.
- `own_app` apps use encrypted Connect Pulumi `ownAppCredentials` config,
  keyed by app id with `clientId` and `clientSecret`. The standalone stack
  injects `<ID>_CLIENT_ID` and `<ID>_CLIENT_SECRET` through its own Secrets
  Manager runtime secret only when the app is live. They may list the scopes
  granted by their registered app; Slack lists its user scopes explicitly.
- Two apps may share an `mcp_url`; each keeps its own entry so migration maps
  each Pipedream app.

## Org setup

`org_setup` is for an app where an admin of the user's organization must do
something at the vendor. Set it only on a gate we've seen or the vendor's docs
state as the default, not on a policy an admin may opt into. The catalog serves
it with `allowlist_url` filled in for the deployment: the exact callback, or a
pattern for Connect's host. Customers render it near Connect. When `required`,
Connect also shows it on its own page before sending the user to the vendor,
because the vendor's error doesn't say what to do.

| App | Required | Gate | Evidence |
| --- | --- | --- | --- |
| datadog (every site), datadog_us5 | yes | Callback in Organization Settings, MCP Server, MCP OAuth Redirect URLs, on the org's own site (each site's settings page is its choice's `settings_url`) | Seen on US1 2026-11-04: without it, Datadog shows raw JSON `invalid_request - Mismatching redirect URI` after login and never returns to Connect. With it, consent, tools, and `search_datadog_dashboards` through the gateway. Same on US5 2026-11-16: the entry is a base-URL prefix, so `https://connect.dev.macro.com/v1/oauth/callback` and `https://connect.macro.com/v1/oauth/callback` cover dev and prod |
| jira | yes | `https://<host>/**` in Atlassian Administration, Connectors, Atlassian MCP server | Consent says "Access to this domain is restricted" without it; macro.com isn't on Atlassian's supported list; the test org carries it |
| github | no | Org owner approves the OAuth app, or that org's repositories stay hidden | GitHub's docs, default on new orgs; macro-inc needed it 2026-11-04 |

Datadog's Technology Partner route isn't known to lift its check: the docs only
say to apply, and its partner OAuth page covers integrations, not MCP.

Every site with an MCP server is a choice under `datadog` since 2026-12-04
(probed that day: US1, US3, US5, EU1, UK1, AP1, AP2, each DCR with issuer equal
to resource). Only US1 and US5 have had a real consent. The gov sites run none.

Not set, on purpose:

- hubspot (live 2026-11-14): Connect's own MCP connector; see [HubSpot, 2026-11-14](#hubspot-2026-11-14).
- notion, airtable, asana: optional policies an admin can turn on, not defaults.
- linear, trello, monday, the rest: docs silent or unread. monday's page refused
  our fetch; PostHog, Cloudflare, and Sentry weren't checked.

## `icon.svg`

Square, single file, under 10 KB, in the vendor's own colors. Customers show it
as an image on a background Connect can't see, so it must read on white and on
near-black and can't depend on `currentColor`, `<style>`, or the OS theme; the
registry test enforces this.

Take the full-color mark from the vendor's press kit or product assets, or
[svg-logos](https://github.com/gilbarbara/logos). A single-color brand gets its
Simple Icons path in the brand's hex. A mark that is black or near-black, or has
black parts, goes on a tile: white mark on the vendor's dark color, or the mark
on white. Never redraw it. Changing the file changes the `?v=` on `icon_url`, so
customers' image caches pick it up.

## Coverage source

[`research/vendor-auth.csv`](research/vendor-auth.csv) records Pipedream
connection counts. The dated table below records the current OAuth probes and
which used apps are available in the catalog. Every used app with a
kept app with a first-party OAuth MCP server has an entry; those behind a
vendor client gate are `pending` until the gate clears (2026-11-04: Figma DCR,
Shopify and Vercel CIMD, Discord, Asana, HubSpot, Dialpad, and Meta Ads
`own_app`; records in `connect/submissions/`).

## Conformance, 2026-10-31

`candidate` means OAuth metadata was available and DCR accepted the Connect callback where applicable. Full sign-in, refresh, tool listing, and a read-only call still require a vendor test account; CIMD acceptance requires the dev deployment. The URLs in each row are the requests used for the OAuth probe.

| App | Connections | Registration | Result | Notes |
| --- | ---: | --- | --- | --- |
| airtable | 23 | `dcr` | `candidate` | Verified on dev with DCR 2026-11-04: consent with write scopes, `list_workspaces`, `create_base`, `create_records_for_table`. CIMD is advertised, but after sign-in Airtable rejected our CIMD client (`invalid client_id or mismatched redirect_uri`). [MCP 401](https://mcp.airtable.com/mcp) · [PRM 200](https://mcp.airtable.com/.well-known/oauth-protected-resource) · [AS 200](https://airtable.com/.well-known/oauth-authorization-server/oauth2/v1) |
| calendly | 18 | `dcr` | `candidate` | Verified on dev 2026-11-03: email signup (Google signup loops), consent, 36 tools, `users-get_current_user`. [MCP 401](https://mcp.calendly.com) · [PRM 200](https://mcp.calendly.com/.well-known/oauth-protected-resource) · [AS 200](https://calendly.com/.well-known/oauth-authorization-server) |
| clickup | 15 | `dcr` | `candidate` | Verified on dev: consent (workspace picker), 67 tools, `clickup_get_workspace_hierarchy`. [MCP 401](https://mcp.clickup.com/mcp) · [PRM 200](https://mcp.clickup.com/.well-known/oauth-protected-resource/mcp) · [AS 200](https://mcp.clickup.com/.well-known/oauth-authorization-server) |
| datadog | 3 | `dcr` | `candidate` | Site picked at connect since 2026-12-04: live check on dev that day choosing US5 (org "Switchboard Check", limited access): 37 tools, `search_datadog_dashboards` ok; the older US1 grant, with no site stored, still reads US1 (38 tools). Verified on dev 2026-11-04 on US1, org "Macro" (trial, not Macro's real org), limited access: consent, tools, `search_datadog_dashboards` returned 11 dashboards through the gateway. The scheduled check sees its token refresh. Consent names the client "Datadog Generic MCP Client", not Macro Connect. [MCP 401](https://mcp.datadoghq.com/v1/mcp) · [PRM 200](https://mcp.datadoghq.com/.well-known/oauth-protected-resource/v1/mcp) · [AS 200](https://mcp.datadoghq.com/.well-known/oauth-authorization-server/v1/mcp) |
| datadog_us5 | 0 | `dcr` | `candidate` | Live check on dev and prod 2026-11-16 on US5, org "Switchboard Check" (free plan, not Macro's real org), limited access: 37 tools, `search_datadog_dashboards` ok. Token refresh seen on both 2026-11-16 ~12:35Z. [PRM 200](https://mcp.us5.datadoghq.com/.well-known/oauth-protected-resource/v1/mcp) · [AS 200](https://mcp.us5.datadoghq.com/.well-known/oauth-authorization-server/v1/mcp) |
| dropbox | 10 | `own_app` | `candidate` | DCR is limited to trusted partners (403 `registration_not_supported`), but `mcp.dropbox.com` takes tokens from a regular Dropbox app. Connect's app is in development status: 500 linked users, then Dropbox production review. Needs `token_access_type=offline` for refresh. Verified on dev 2026-11-04: consent, 44 tools, `get_usage_and_quota`. [MCP 401](https://mcp.dropbox.com/mcp) · [PRM 200](https://mcp.dropbox.com/.well-known/oauth-protected-resource/mcp) · [AS 200](https://www.dropbox.com/.well-known/oauth-authorization-server) |
| granola | 21 | `cimd` | `candidate` | Verified on dev: consent and 7 tools; tool calls need a Granola account, created only in its desktop app. [MCP 401](https://mcp.granola.ai/mcp) · [PRM 200](https://mcp.granola.ai/.well-known/oauth-protected-resource) · [AS 200](https://mcp-auth.granola.ai/.well-known/oauth-authorization-server) |
| jira | 15 | `cimd` | `candidate` | Verified on dev 2026-11-04 on `/v2/mcp`: 26 tools, `getVisibleJiraProjects`, `createJiraIssue`, and `searchJiraIssuesUsingJql` through the gateway, plus a full Macro import. `/v1/mcp/authv2` answers 401 `scope does not match` on data tools. Each Atlassian org admin must add `https://<connect-host>/**` under Admin → Connectors → Atlassian MCP server, or consent shows "Access to this domain is restricted". [MCP 401](https://mcp.atlassian.com/v2/mcp) · [PRM 200](https://mcp.atlassian.com/.well-known/oauth-protected-resource/v2/mcp) · [AS 200](https://auth.atlassian.com/.well-known/oauth-authorization-server/VCeDsk8ZHncYF1g234fKtc4lNipbBhu3) |
| linear | 229 | `cimd` | `candidate` | Verified on dev 2026-10-31: CIMD client accepted, consent, 70 tools, a read call; token refresh seen live 2026-11-03. [MCP 401](https://mcp.linear.app/mcp) · [PRM 200](https://mcp.linear.app/.well-known/oauth-protected-resource/mcp) · [AS 200](https://mcp.linear.app/.well-known/oauth-authorization-server) |
| meta_ads | 0 | `own_app` | `pending` | Meta's own hosted MCP; replaces Pipeboard. Registration endpoint refuses Connect (`Dynamic registration is not available for this client`); needs a Meta developer app ([record](../submissions/meta.md)). [MCP 401](https://mcp.facebook.com/ads) · [PRM 200](https://mcp.facebook.com/.well-known/oauth-protected-resource/ads) · [AS 200](https://www.facebook.com/.well-known/oauth-authorization-server/ads) · [register 400](https://mcp.facebook.com/.well-known/register/ads) · [docs](https://developers.facebook.com/documentation/ads-commerce/ads-ai-connectors/ads-mcp-server/ads-mcp-server-get-started) |
| mercury | 0 | `dcr` | `candidate` | Mercury's own hosted MCP; read and offline_access only (write scopes not requested). DCR accepted Connect callback (HTTP 201, public client). Conformance needs a Mercury business account. [MCP 401](https://mcp.mercury.com/mcp) · [PRM 200](https://mcp.mercury.com/.well-known/oauth-protected-resource) · [AS 200](https://mcp.mercury.com/.well-known/oauth-authorization-server) · [auth.md](https://mercury.com/auth.md) |
| netlify | 11 | `dcr` | `candidate` | Verified on dev 2026-11-04: consent as connect@ from Macro dev, 13 tools, `get-user` and `get-teams` through the gateway. The account has no projects. Authorize's invisible reCAPTCHA Enterprise check stalled the automated browser on 2026-11-02 and passed this time; why isn't known. That grant had no refresh token and died 2026-11-13; re-consent was blocked by the same check until 2026-11-19, when it went through with `offline_access`. Live check on dev 2026-11-21: 13 tools, `tools/list` as the read, token refreshed. Prod consented 2026-11-21 under Connect Check, passes ([netlify.md](../submissions/netlify.md)). [MCP 401](https://netlify-mcp.netlify.app/mcp) · [PRM 200](https://netlify-mcp.netlify.app/.well-known/oauth-protected-resource/mcp) · [AS 200](https://netlify-mcp.netlify.app/.well-known/oauth-authorization-server) |
| notion | 683 | `cimd` | `candidate` | Verified on dev 2026-10-31: CIMD client accepted, consent, 68 tools, a read call; token refresh seen live 2026-11-03. [MCP 401](https://mcp.notion.com/mcp) · [PRM 200](https://mcp.notion.com/.well-known/oauth-protected-resource/mcp) · [AS 200](https://mcp.notion.com/.well-known/oauth-authorization-server) |
| paypal | 1 | `dcr` | `candidate` | Live check on dev 2026-11-14 and prod 2026-11-16: consent as connect@ through PayPal's Log in with PayPal screen, 5 tools, `list_invoices`; token refreshed 11:21Z, after the first hour. [MCP 401](https://mcp.paypal.com/mcp) · [PRM 200](https://mcp.paypal.com/.well-known/oauth-protected-resource/mcp) · [AS 200](https://mcp.paypal.com/.well-known/oauth-authorization-server) |
| posthog | 11 | `cimd` | `candidate` | Verified on dev 2026-10-31: CIMD client accepted, consent, 1 tool, a read call. [MCP 401](https://mcp.posthog.com/mcp) · [PRM 200](https://mcp.posthog.com/.well-known/oauth-protected-resource/mcp) · [AS 200](https://oauth.posthog.com/.well-known/oauth-authorization-server) |
| shopify | 7 | `cimd` | `candidate` | Gated: `setup.shopify.com/oauth/authorize` answers `unauthorized_client` for our CIMD client (2026-11-03), and for any unknown client ID, while an approved client (Claude's) passes the client check. Shopify allowlists CIMD clients; no public way to apply found. The global endpoint is the merchant Admin MCP (`list-orders`, `list-customers`, `search_products`, `graphql_query`, `switch-shop`); `setup.shopify.com/auth` takes CIMD with a public client. [MCP 200](https://mcp.shopify.com/mcp) · [PRM 200](https://mcp.shopify.com/.well-known/oauth-protected-resource/mcp) · [AS 200](https://setup.shopify.com/.well-known/oauth-authorization-server/auth) |
| stripe | 11 | `dcr` | `candidate` | Live check on dev 2026-11-15 and prod 2026-11-16: consent as connect@ (Google sign-in) to its sandbox only, Read access, 11 tools, `list_available_accounts_or_orgs` (one account, `livemode: false`). Access tokens last an hour and refresh fine, but the grant ends about 14 days after consent whatever the refreshes (prod's died 2026-11-30 with `invalid_grant`). Signup's hCaptcha was solved by a person on 2026-11-12. [MCP 401](https://mcp.stripe.com) · [PRM 200](https://mcp.stripe.com/.well-known/oauth-protected-resource) · [AS 200](https://access.stripe.com/.well-known/oauth-authorization-server/mcp) |
| todoist | 21 | `cimd` | `candidate` | Verified on dev: consent, 47 tools, `find-projects`. [MCP 401](https://ai.todoist.net/mcp) · [PRM 200](https://ai.todoist.net/.well-known/oauth-protected-resource/mcp) · [AS 200](https://todoist.com/.well-known/oauth-authorization-server) |
| trello | 23 | `cimd` | `candidate` | Own server, needs its scopes requested explicitly: with none, consent lands on the Atlassian Rovo server (41 Jira and Confluence tools). Verified on dev 2026-11-04 with them: consent names Trello (one workspace per connection; an account with none can't finish), 15 tools, `trelloReadBoard`. [MCP 401](https://mcp.trello.com/v1) · [PRM 200](https://mcp.trello.com/.well-known/oauth-protected-resource/v1) · [AS 200](https://auth.atlassian.com/.well-known/oauth-authorization-server/VCeDsk8ZHncYF1g234fKtc4lNipbBhu3) |
| vercel | 5 | `cimd` | `blocked` | Vendor requires client review before use; pending approval despite advertised CIMD/DCR. [MCP 401](https://mcp.vercel.com) · [PRM 200](https://mcp.vercel.com/.well-known/oauth-protected-resource) · [AS 200](https://vercel.com/.well-known/oauth-authorization-server) |
