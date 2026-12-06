---
vendor: google
apps: [google_ads]
state: excluded
portal: https://console.cloud.google.com/google/ads-apis/overview?project=macro-connect
account: connect@macro.com (GCP project macro-connect, 396415055930)
submitted: 2026-11-04
last_contact: 2026-11-04
next_action: None. Dropped by Eric 2026-11-04; do not chase Google on it
next_action_owner: agent
due:
---

## Requirements

Google publishes no hosted Google Ads MCP URL. Its guide has one line: "Allowlisted participants of the hosted endpoint pilot can also refer to the hosted MCP setup guide". That setup page returns 404. No form or eligibility criteria are published. The pilot allowlists Cloud projects, and the only route Google names is the "Google Account manager who enrolled you".

Unauthenticated `initialize` returned 404 on 2026-11-03 at `googleads.googleapis.com/mcp`, `/mcp/v1`, `/mcp/v21`, `/mcp/v24`, `googleadsmcp.googleapis.com/mcp`, `/mcp/v1`, `adsmcp.googleapis.com/mcp`, `/mcp/v1`, and `googleads-mcp.googleapis.com/mcp`. The registry URL is a placeholder.

Once allowlisted:

- Consent uses the existing Google OAuth client with scope `https://www.googleapis.com/auth/adwords`. While the consent screen is in Testing, each connecting Google account must be added as a test user. Testing also caps at 100 users, with 7-day refresh tokens.
- Developer tokens ended on 2026-09-09; access levels sit on the Cloud project. A manager account is not required.
- Production accounts need at least Explorer (2,880 operations a day, automated review). Basic (15,000 a day) needs brand verification. Standard (unlimited) needs a manual audit, up to 10 business days. Project billing may matter: Google lists free-trial and suspended-billing projects as a known cause of Explorer and Basic rejections.
- The scope's class (sensitive or restricted) is not shown in Google's scope docs or the console's scope picker. Read it from the verification flow when filing.

## Why we don't host Google's server

[googleads/google-ads-mcp](https://github.com/googleads/google-ads-mcp) is Google's own code, but it runs on whoever hosts it. Running it for Macro's users fails on two counts:

1. [Google Ads Developer Policies](https://support.google.com/adspolicy/answer/6169371), "Programmatic use": "Google prohibits third-party hosted interface, secondary API, wrapper service, or MCP server, proxy endpoint, or any similar service that solely replicates, wraps, or re-exposes Google Ads programmatic capabilities as an intermediate layer". The exemption covers open-source tools "where the end-users download the software and connect it to Google Ads using their own access credentials", which is not a hosted gateway. Google [says](https://ads-developers.googleblog.com/2026/08/making-google-ads-more-secure-with.html) its compliance team is reviewing existing integrations.
2. `connect/docs/catalog.md`: an app enters only when the vendor runs the server.

Google "may review developer requests to provide secondary programmatic interfaces", against RMF adherence, measurement transparency, immutable per-advertiser logs, and third-party security assessments such as SOC 2 Type II. Connect has no SOC 2. Not worth pursuing before the pilot answer.

## Log

- 2026-11-03: A Macro admin asked for Google Ads. Read Google's docs and policy, probed the URLs above, enabled the Google Ads API in `macro-connect` (Test access; no Explorer application, since there is nothing permitted to use it with yet). Registered `pending`.
- 2026-11-04: The same admin emailed a Google contact asking to allowlist project 396415055930 and for the setup guide (the public link is 404), with connect@macro.com as the pilot contact.
- 2026-11-04: Dropped. Eric: "idgaf about google ads i care about google drive". No more effort or asks; the admin's mail to the Google contact is not being followed up. Registry entry stays `pending`, cut from the catalog.
