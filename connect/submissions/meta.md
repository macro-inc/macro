---
vendor: meta
apps: [meta_ads]
state: submitted
portal: https://developers.facebook.com/apps
account: Meta app "Macro Ads" 1719445282884616 in the Macro.com business portfolio, created by a Macro admin (the app owner); secret in Pulumi ownAppCredentials.meta_ads and Tod credential CONNECT_META_ADS_CLIENT_SECRET
submitted: 2026-11-19
last_contact: 2026-12-04
next_action: Macro's ads admin (an admin of the Macro Ads app; the operator has no Facebook account) reads the App Review request status, asked 2026-12-03 in the Meta Ads thread; act on what she reports (answer a reviewer question or fix a rejection the same day); on approval, consents open to everyone
next_action_owner: agent
due: 2026-12-11
---

## Requirements

Meta hosts the server at `https://mcp.facebook.com/ads` (POST only; 401 with
`resource_metadata`). The AS is `https://www.facebook.com/ads`: authorize at
`www.facebook.com/v26.0/dialog/oauth` (Facebook Login for Business), token at
`graph.facebook.com/v26.0/oauth/access_token`, PKCE S256, refresh_token
advertised, token auth `none`.

The metadata advertises `https://mcp.facebook.com/.well-known/register/ads`,
but it answers 400 `Dynamic registration is not available for this client` for
a public client with Connect's callback, so this is `own_app`. No CIMD. Meta's
get-started page has clients pass a Meta app ID as the OAuth client ID, on an
app with the "Create & manage ads with ads MCP server" use case and the
client's redirect URL set in Facebook Login for Business.

Minimum permissions per Meta: `ads_mcp_management` plus `ads_read` or
`ads_management`; `catalog_management`, `business_management`,
`pages_show_list`, and `instagram_basic` unlock more tools. The docs list
about 80 tools, not counting A/B tests and activity logs. Write tools create
entities paused; `ads_activate_entity` is what spends budget.

Unknown until a real app exists:

- The docs don't say whether other people's accounts need App Review, Advanced
  Access, or Business verification for this server. The Marketing API docs
  require Advanced Access (App Review) for `ads_read`/`ads_management` on other
  people's ad accounts, so assume yes for everyone outside the app's roles.
  Until then, only people with a role on the app can consent.
- App Review: ppc.land (2026-07-18) says agencies and partners managing other businesses' data must get Advanced Access on `ads_mcp_management` through App Review. Assume that applies to Connect for anyone without an app role.
- Whether the token exchange works with no secret, as the metadata says; the
  own-app config carries `clientSecret`.
- Whether refresh tokens are really issued. Facebook Login tokens usually don't
  refresh.

Testing needs an ad account: Connect has none. Macro's ads admin runs Macro's ad account, so she tests
with an app role.

Help page for access without a Meta app, not readable by fetch:
`facebook.com/business/help/1456422242197840`.

## Who can do what

Only an admin of app 1719445282884616 can see its dashboard, Security Center,
or App Review: today that's the app owner, a Macro admin. Connect's operator has no Facebook
account (the 11-03 signup needs a real birthday and gender), so it can't read
the app's state or file anything. Every portal step below is the app owner's; the
operator writes the text and makes the links.

## Gates, in order

1. **Business verification** of the Macro.com portfolio (Business Settings →
   Security Center → Start verification). Legal name Coparse, Inc. dba Macro,
   https://macro.com, address and documents from the app owner. Meta says days to
   weeks. Advanced Access on the ads permissions isn't granted without it.
2. **App settings → Basic**, all required before App Review accepts a filing:
   - Privacy Policy URL: https://connect.macro.com/privacy
   - Terms of Service URL: https://connect.macro.com/terms
   - User data deletion: "Data deletion instructions URL",
     https://connect.macro.com/privacy (section "Retention and deletion":
     disconnecting deletes the tokens and record; full deletion via
     support@macro.com; revoke at Meta under Settings → Business integrations).
   - App icon 1024×1024; category Business and pages; contact email
     connect@macro.com; App domains connect.macro.com.
3. **App Review → Permissions and features**: request Advanced Access on the
   permissions below, with the text, one screencast, and the data-handling
   answers, then Submit. Business verification must be Verified first.
4. **Publish** the app (App mode Live) now, not after approval. Meta refuses any
   ad creative that makes a new Page post (single image, PAC, carousel) while
   the app is in Development mode, even for app-role users: error 100 / 1885183
   "Ads creative post was created by an app that is in development mode"
   (seen 2026-11-19 on prod). Uploads, reads, boosting an
   existing post, and drafts work in Development mode. Live mode needs only the
   Basic settings above; un-approved permissions still work only for app roles.

## What to request (first filing)

`ads_mcp_management`, `ads_read`, `ads_management`, `pages_read_engagement`.
Meta's minimum for the server is `ads_mcp_management` plus one of the two ads
permissions, each permission filed needs its own on-screen use, and the form
refuses `ads_management` without `pages_read_engagement` ("Your submission must
include pages_read_engagement to use ads_management"). Each one also needs a
completed API test call on the app's Testing page, which can take 24 hours to
show. `catalog_management`,
`business_management`, `pages_show_list`, `instagram_basic` (in the registry's
scopes today) go in a second filing once the first is approved; until then
outside users get only what's approved, and the catalog and page tools fail
for them.

Use-case text, one per permission (paste as is):

- **ads_mcp_management**: Macro Connect is the OAuth and MCP gateway that lets
  an AI product (Macro's AI workspace at macro.com is the first) call Meta's
  own ads MCP server (mcp.facebook.com/ads) on behalf of a person who connected
  their own Facebook account through Facebook Login for Business. We need this
  permission because the ads MCP server requires it for every tool call. Each
  call is made only when that person asks their assistant to do something with
  their ads, and the response goes back only to that person.
- **ads_read**: People connect Meta so their assistant can answer questions
  about their own ad accounts: list the ad accounts they manage, and read
  campaigns, ad sets, ads, and performance insights (spend, reach, results)
  when they ask, e.g. "how did last week's campaigns do". Data is read on
  request and shown to that person only; we don't store responses or use them
  for anything else.
- **ads_management**: People ask their assistant to change their own ads:
  create a campaign, ad set, or ad (Meta's server creates them paused), edit
  budgets or targeting, or pause something. Every change is one the person
  asked for in that conversation, on an ad account they already manage. We
  never activate spend on our own.
- **pages_read_engagement**: Ads run as a Facebook Page, so when a person asks
  their assistant to create or edit an ad, it reads the Pages they manage (name
  and ID) and the post they want to boost, to pick the Page the ad runs as and to
  promote an existing post when they ask, e.g. "boost last week's post". It
  reads only Pages that person chose when connecting, on request, shows the
  result only to them, and never posts, comments, or stores Page content.

Data handling (App Review "Data handling" questions):

- Data processors / service providers with access to Platform Data: Amazon Web
  Services (hosting; tokens encrypted at rest with KMS).
- Responsible entity: Coparse, Inc. dba Macro, United States.
- Requests from public authorities in the past 12 months: none.
- Policies for such requests: we require valid legal process, review it, and
  disclose only what it compels (Macro's terms and privacy policy).
- What we store: the person's grant (scopes, when), and the encrypted access
  token; tool responses pass through, not stored. Retention: until the person
  disconnects; then token and record are deleted.

## Screencast (one video, about 2 minutes, English UI, no narration needed)

Meta wants the whole flow, from a logged-out start to the data on screen.
Captions on screen say which permission each step uses.

1. Connect's page for Meta Ads (a connect link the operator mints, valid 10
   minutes): "Connect Meta Ads".
2. Facebook Login for Business: log in, pick the business and ad accounts,
   the permission list, Continue.
3. Back on Connect: connected.
4. The person's assistant uses it: "which ad accounts do I have" (ads_read +
   ads_mcp_management), "how did my campaigns do last 7 days" (ads_read), "make
   a paused test campaign" then "rename it" (ads_management).

Steps 1-3 need an app-role Facebook login, so the app owner records them (or shares his
screen on a call while the operator records). Step 4 the operator records on
Macro dev as connect@, the same way as Google's Drive video, using the grant
from steps 1-3 (they consent into connect@'s dev slot, which also restores
the dev live check). Shown as one cut; upload the mp4 straight to App Review.

## Log

- 2026-11-03: The ads admin asked to replace Pipeboard. Probed; DCR refused; pending entry `crates/connect_registry/apps/meta_ads`.
- 2026-11-03: Facebook signup requires a birthday and gender; asked Eric. Password in Doppler `CONNECT_META_PASSWORD`.
- 2026-11-13: Re-probed. Registration endpoint is an allowlist keyed on `client_name`: "Claude" and "Claude Code" get Meta's pre-registered app (id 4510005499318155, claude.ai callback only), "ChatGPT" is known but redirect-locked, anything else gets "Dynamic registration is not available for this client". Grant types issued: authorization_code only (no refresh in the registered client). Still `own_app`. The ads admin and the app owner asked again to replace Pipeboard ($99/mo Premium); asked the ads admin to create the Meta app.
- 2026-11-14: The app owner created "Macro Ads" (app 1719445282884616) in the Macro.com business portfolio with the ads MCP use case and both Connect callbacks; secret handed over through a one-time page that checked it against Graph. Registry entry live; Pulumi ownAppCredentials.meta_ads on dev and prod. Unpublished, Macro.com unverified: app-role users only until App Review and business verification.
- 2026-11-15: App Review packet written (gates, permissions, use-case text, data handling, screencast script). Business verification state unknown to the operator (no portal access); asked the app owner. Dev slot still has no meta_ads grant.
- 2026-11-17: Business verification: Verified (the ads admin, 16:56Z). The ads admin consented on dev at 20:14Z (connect@'s slot: ads_mcp_management, ads_read, ads_management + the four extras) and recorded the consent (27 s, already logged in to Facebook, so "Continue as"; FLfB here asks for Businesses, Pages and Instagram, no ad-account picker; it lands back in Macro, not on Connect's page). Recorded the data half on Macro dev as connect@: Settings > Integrations shows Meta Ads connected, then Macro's assistant calls ads_get_ad_accounts, ads_get_ad_entities (30-day spend/impressions/clicks), ads_create_campaign (Meta staged it as an unpublished draft, no budget), ads_update_entity (rename), then discarded the draft. Stitched with captions naming each permission: meta-app-review-screencast.mp4, 5:33, 1920x1080, posted to the Meta Ads channel thread with a paste-in Macro doc (where to click, per-permission text with timestamps, reviewer note, data handling). Macro only lists a Connect grant after `/pipedream/mcp/connect/complete`; a grant made from a raw connect link needs that POST (as the user) before Macro shows it. The ads admin files; the operator has no portal access.
- 2026-11-17: The ads admin (Macro.com portfolio admin) got Business verification to Verified; consented on dev into connect@'s slot and recorded the consent; operator recorded the data half and stitched the screencast.
- 2026-11-18: Filing the first submission, Meta refused `ads_management` without `pages_read_engagement`. Editing campaigns is the point, so the submission is held, not filed reads-only. Added `pages_read_engagement` to the registry scopes; the ads admin reconnects with it, the operator makes a Graph call on a Page with that grant, and all four are filed together once the Testing page counts it.
- 2026-11-19: The ads admin reconnected on dev with the Macro.com Page (16:51Z); Graph confirmed pages_read_engagement granted and Page reads work. Recorded the pages_read_engagement screencast on Macro dev as connect@ (meta-pages-read-engagement-screencast.mp4, 3:24, captions): Settings > Integrations connected, the assistant lists the Pages the person can run ads as and the one the ad account runs under (ads_get_user_pages, ads_get_ad_account_pages), builds a boosted-post creative from an existing Macro.com post with Meta's preview, then deletes it (Graph status DELETED; no campaign, ad set or ad). Meta's ads MCP has no follower or Page-feed tool, so the use-case text no longer claims follower counts. Neither recording shows Facebook's consent screen asking for pages_read_engagement; offered the ads admin a fresh link to record one.
- 2026-11-19: Submitted. The ads admin filed App Review (she reported 5 permissions: ads_mcp_management, ads_read, ads_management, pages_read_engagement, and one she didn't name; the operator can't read the App Review page) with site URL https://macro.com/app and a reviewer login: a Macro prod test account on its own team, on the Experimental Features cohort by exact email, whose sign-in codes go to a mail.tm inbox (Tod credentials CONNECT_MAILTM_META_REVIEW_EMAIL / _PASSWORD). If the codes stop arriving (mail.tm rotates domains), make a new mail.tm address and swap it into the cohort. App "Macro Ads" 1719445282884616 is now Live mode, so gate 4 is done. Check status 2026-12-03.
- 2026-11-20: Sweep, no change seen. No portal access (no Facebook account), so the App Review page wasn't read. Graph with the app token: app "Macro Ads" answers; its `/permissions` edge lists nothing approved yet. No Meta mail since the 11-19 filing (mail log, filtered mail). Due stays 2026-12-03.
- 2026-11-21: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail since the 11-19 filing (mail log, filtered mail). Due stays 2026-12-03.
- 2026-11-22: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail since the 11-19 filing (mail log, filtered mail). Due stays 2026-12-03.
- 2026-11-23: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail since the 11-19 filing (mail log, filtered mail). Due stays 2026-12-03.
- 2026-11-24: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail since the 11-19 filing (mail log, filtered mail). Due stays 2026-12-03.
- 2026-11-25: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. Due stays 2026-12-03.
- 2026-11-26: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail. Due stays 2026-12-03.
- 2026-11-27: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail. Due stays 2026-12-03.
- 2026-11-28: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail. Due stays 2026-12-03.
- 2026-11-29: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail. Due stays 2026-12-03.
- 2026-11-30: Sweep, no change seen. No portal access (no Facebook account). Graph with the app token: app "Macro Ads" answers; `/permissions` still lists nothing approved. No Meta mail. Due stays 2026-12-03.
- 2026-12-03 ~01:10Z: Due today, no change seen. Graph with the app token: app "Macro Ads" answers, `/permissions` still lists nothing approved, two weeks after filing. No Meta mail (mail log, filtered mail). The App Review page is admin-only (the app owner and the ads admin), so asked the ads admin in the Meta Ads thread to read its status and post any reviewer notes. Reviewer login checked: a prod sign-in code for the review account reached its mail.tm inbox in 10 s (domain still euploading.com). The inbox held no earlier mail, but mail.tm keeps none for long, so that says nothing about whether a reviewer signed in. Due 2026-12-03 -> 2026-12-05.
- 2026-12-04: Sweep, no change seen. Graph with the app token: app "Macro Ads" answers, `/permissions` still empty. No Meta mail. The ads admin hasn't answered the 12-03 ask in the Meta Ads thread yet; not re-pinged. Due stays 2026-12-05.
- 2026-12-04 22:27Z: The ads admin read App Review in Meta's dashboard (asked in her DM): the app is live (its mode, not the review), and the requested permissions have "not yet been reviewed". The 11-19 submission is still in Meta's queue: nothing to fix, no reviewer question. Next: ask the ads admin again 2026-12-11, or act at once on anything Meta sends. Due 2026-12-05 -> 2026-12-11.
- 2026-12-05: Sweep, no change seen. No portal access (App Review is admin-only). Graph with the app token: app "Macro Ads" answers, `/permissions` still empty. No Meta mail. Due stays 2026-12-11 (ask the ads admin again then).
