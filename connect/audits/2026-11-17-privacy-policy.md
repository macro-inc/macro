# Privacy policy audit, 2026-11-17

> Note, 2026-12-06: Connect's pricing and payment code was removed when Connect
> moved into this repository ([the monorepo move](../docs/monorepo.md#no-pricing-or-payment)).
> This audit describes the code before that.

- **Audited:** `services/connect_api/pages/privacy.html` (served at
  `https://connect.macro.com/privacy`), "Effective 2026-11-06". Its text last
  changed in 26d6c8d / 523a270 (2026-11-06); 9300bcf (2026-11-12) only moved
  the page into the shared layout.
- **Code audited:** commit `71141434d0b79b7b30ee6e494c1d3025e0291321` (origin/main).
- **Date:** 2026-11-17.
- **Auditor:** independent review agent, not the policy's author.
- **Method:** I split the policy into single factual claims and checked each
  against `services/`, `crates/`, `infra/` (Pulumi: the deployed config),
  `registry/`, `docs/`, `submissions/` and the migrations. I had no network
  access and no AWS or database access, so anything that depends on live state
  (IAM membership, who signs in, what the prod database holds) is UNVERIFIABLE
  unless the repo proves it. Every `file:line` below was opened and checked at
  the audited commit. Where I was unsure between two verdicts, I picked the
  worse one and say why.

Verdicts: TRUE / FALSE / PARTLY TRUE / UNVERIFIABLE.

| # | Claim (short) | Verdict |
| --- | --- | --- |
| 1 | Operator, scope, effective date | TRUE |
| 2 | What is stored: user identifier, tool, scopes, connect time | PARTLY TRUE |
| 3 | Tokens encrypted at rest, per-grant key wrapped by AWS KMS | TRUE |
| 4 | Request and response pass through; contents not stored | TRUE |
| 5 | Logs and traces hold timing, status codes, error details | PARTLY TRUE |
| 6 | Tokens used only for requests the product asks for, and refresh | PARTLY TRUE (post-disconnect Slack use fixed 2026-11-18; export and App Home by design) |
| 7 | No selling, advertising, or AI training | UNVERIFIABLE |
| 8 | Google API Services User Data Policy / Limited Use | UNVERIFIABLE |
| 9 | Google: requests only the access the product's tools need | PARTLY TRUE |
| 10 | Google: reads or changes data only when the authorized product asks | TRUE |
| 11 | The authorized product is "today, Macro" | UNVERIFIABLE |
| 12 | Calendar: list, create, update events | PARTLY TRUE |
| 13 | Gmail: search, read, draft, label, trash | PARTLY TRUE |
| 14 | Drive: all files, the listed operations, short-lived converted copies | PARTLY TRUE |
| 15 | Docs and Sheets: read and edit | TRUE |
| 16 | Analytics and Search Console: read-only | TRUE |
| 17 | The Google list covers the Google products Connect connects | FALSE (resolved 2026-11-17) |
| 18 | Google data passed only to the authorized product | TRUE |
| 19 | No person at Macro reads Google data except for support, security, law | UNVERIFIABLE |
| 20 | Sharing only with the product, the tool, and AWS | TRUE |
| 21 | Tokens kept while the connection exists | PARTLY TRUE (backups: not fixable in code, 2026-11-18) |
| 22 | Disconnect deletes tokens and connection record | PARTLY TRUE (leftovers fixed 2026-11-18; usage rows, logs, backups remain) |
| 23 | Google revoke on disconnect, with the shared-authorization exception | TRUE |
| 24 | If Google can't be reached, tokens and record are still deleted | TRUE |
| 25 | Delete all your Connect data by emailing support@macro.com | UNVERIFIABLE |
| 26 | You can also revoke in the tool's own settings | TRUE |
| 27 | Disconnecting is done "in the product you use" | UNVERIFIABLE |
| 28 | Tokens encrypted in transit | PARTLY TRUE |
| 29 | Production access limited to the people who operate the service | FALSE (`/admin` part fixed in 762c9a6) |
| 30 | Meta Ads covered by the general sections | TRUE (gap noted) |
| 31 | "We will post changes here and update the effective date" | PARTLY TRUE |

---

## 1. Operator, scope, effective date

> "Effective 2026-11-06. Macro Connect is operated by Coparse, Inc. dba Macro ("Macro", "we"). This policy covers the Macro Connect service at connect.macro.com."

**Verdict: TRUE**

- `services/connect_api/pages/privacy.html:2` holds this text. It has been the same since 2026-11-06 (see `git log` above).
- `submissions/meta.md:65`: the legal name given to Meta is "Coparse, Inc. dba Macro". That matches.
- `infra/Pulumi.prod.yaml:3`: the prod public host is `connect.macro.com`.
- Note: `connect.dev.macro.com` (`infra/CLAUDE.md`, dev stack) also holds real test grants, and this policy does not cover it. That is out of scope here.

## 2. What is stored

> "the identifier the product you use gives us for your account, the tool you connected, the permissions (scopes) you granted, and when you connected;"

**Verdict: PARTLY TRUE.** Every item listed is stored. The list leaves out other per-user data the service also stores.

What is listed, and where it is stored:
- `services/connect_api/migrations/20261030180344_create_connect_store.sql:16-26`: `connections` holds `external_user_id`, `app_id`, `scopes`, `created_at`, plus `status` and `updated_at`.

What is stored but not listed:
- `20261030181717_oauth_flow.sql:4-7`: each connection's OAuth issuer, client id, and registration kind.
- `20261111160000_connection_tenants.sql:4-11` and `20261112040000_tenant_clients.sql:37`: the user's vendor account (for example a Zendesk subdomain) and its MCP URL, keyed by `external_user_id`.
- `20261113000000_slack_bots.sql:5-15`: a second token per Slack connection, the workspace bot token (encrypted), plus the Slack `team_id` and `slack_user_id`.
- `20261113010000_slack_home.sql:5-11`: `tool_calls` stores the tool name, whether it worked, and when, for each call through an API connector. That covers Google Drive, Forms, Meet, Tasks, YouTube and Slack (`services/connect_api/src/mcp/api_connector.rs:298-300`). The newest 50 per connection are kept (`services/connect_api/src/slack_home/store.rs:10`).
- `20261112000000_customer_billing.sql:26-32`: `usage_users` stores `external_user_id` for every month the user was active. It is written by `services/connect_api/src/outbound/account_store.rs:564`.
- 2026-11-18: `connections.vendor_account`, a SHA-256 of the vendor's id for the user (Google `sub`, Slack `team:user`), now listed in the policy.
- `20261030181717_oauth_flow.sql:9-38`: `connect_sessions` and `oauth_states` hold `external_user_id`, `app_id`, `redirect_url` and a trace id.
- `20261104220000_customer_app_clients.sql:3-15`: a user's own vendor OAuth app and its encrypted secret, keyed by `external_user_id`.

## 3. Token encryption at rest

> "the OAuth access and refresh tokens the tool issued, encrypted at rest with a per-grant key wrapped by AWS KMS."

**Verdict: TRUE**

- `services/connect_api/src/outbound.rs:611-618`: `EnvelopeCipher::seal` asks the wrapper for a fresh data key on every seal, then encrypts the grant with AES-256-GCM. The AAD binds the customer and connection.
- `services/connect_api/src/outbound.rs:496-505`: the KMS wrapper calls `GenerateDataKey` with an encryption context of (customer, connection). The key is per grant, and a new one is made on every re-seal.
- `services/connect_api/src/main.rs:1685`: KMS is used whenever `CONNECT_KMS_KEY_ID` is set.
- `infra/index.ts:370`: prod sets `CONNECT_KMS_KEY_ID` to the grant key.
- `infra/index.ts:159-206`: the grant key itself, with rotation on.
- `infra/index.ts:318`: RDS storage is also encrypted.
- The schema keeps only ciphertext: `create_connect_store.sql:28-37`.

## 4. Request and response contents

> "the request and the tool's response pass through Macro Connect to that product. We do not store their contents."

**Verdict: TRUE** (as far as the code shows). Metadata is stored; see claim 2.

- `services/connect_api/src/mcp.rs:100-119`: the request body is held in memory only (up to the retry limit) so it can be replayed once after a 401.
- `services/connect_api/src/mcp.rs:268-310`: the response is streamed through to the product. Only its byte count and time to first byte are recorded on the span.
- No migration has a column for request or response bodies. The only per-call row is `tool_calls` (tool name, ok, time), at `20261113010000_slack_home.sql:5-11`.
- On the Drive connector, `services/connect_api/src/mcp/api_connector/google_drive.rs:583-607` reads file content through Connect's process, and that content is not persisted. The temporary converted copy lives in the user's own Drive, not with Connect (see claim 14).
- Logs: see claim 5. No log statement records a body. The span fields at `services/connect_api/src/mcp.rs:134-138` carry only the JSON-RPC `method` (for example `tools/call`), not the arguments.

## 5. Logs and traces

> "We keep operational logs and traces (timing, status codes, error details) to run and secure the service."

**Verdict: PARTLY TRUE.** Logs hold more than timing, status codes and error details. Traces are not kept anywhere in prod.

- **No trace exporter in prod.** `crates/connect_platform/src/telemetry.rs:31-34,44-50` exports spans only when an `OTEL_EXPORTER_OTLP_*` endpoint is set. The prod runtime secret (`infra/index.ts:355-393`) sets none. Spans reach only the stdout `fmt` layer (`telemetry.rs:52-57`), which goes to CloudWatch (`infra/index.ts:548-555`). So "traces" are not kept. This overstates; it does no harm.
- **Retention is not stated in the policy.** It is 30 days on prod (`infra/index.ts:128-131`).
- **Identifiers in logs:**
  - `customer_id`, `app_id` and `connection_id` appear in span fields and warnings: `services/connect_api/src/mcp.rs:134-138`, `services/connect_api/src/domain/oauth.rs:1846-1849`.
  - An `external_user_hash` that is an unsalted SHA-256 of the product's user identifier: `services/connect_api/src/domain.rs:499-502`, used at `services/connect_api/src/domain/oauth.rs:1806` and `services/connect_api/src/domain.rs:323`. If that identifier is an email or another guessable value, the hash can be reversed with a dictionary.
  - The Slack workspace `team_id`: `services/connect_api/src/slack_home.rs:280-284`.
  - Stripe SetupIntent ids: `services/connect_api/src/card.rs:166`.
- **Vendor text in error details:**
  - `services/connect_api/src/mcp/api_connector/google_drive.rs:604` logs a `DriveError` whose `message` is Google's own error string (`services/connect_api/src/outbound/google_drive.rs:321-329`). It can carry file ids.
  - `services/connect_api/src/mcp.rs:295` logs a `reqwest::Error` with `Debug`, which includes the vendor MCP URL. For tenant apps that URL names the user's vendor account.
  - `#[instrument(err)]` and `error = ?error` on OAuth failures (`services/connect_api/src/main.rs:829,1148`, `services/connect_api/src/domain/oauth.rs:1486`) print `Error::Storage(rootcause::Report)` (`services/connect_api/src/domain.rs:16`), which can contain database error text.
- **Tokens are kept out of logs on purpose:**
  - Revocation sends the token in the form body, not the URL: `services/connect_api/src/outbound/oauth.rs:747-756`.
  - `RevokeError` never carries a vendor body: `services/connect_api/src/domain/oauth.rs:470-479`.
  - The request span records only the method: `crates/connect_platform/src/http.rs:30`.
  - I found no token, body or file name logged.

## 6. Token use

> "We use your tokens only to make the requests you ask the connected product to make, and to refresh those tokens."

**Verdict: PARTLY TRUE.**

> **Fixed (Slack after disconnect), 2026-11-18.** Disconnect publishes the
> user's "disconnected" App Home before it deletes the connection, bounded at
> 5 s, and never after: once the connection is gone its bot token isn't
> read or used (`SlackHome::disconnecting`, `services/connect_api/src/domain/oauth.rs`).
> Test: `slacks_install_stores_the_bot_beside_the_users_grant_until_disconnect`
> (`services/connect_api/src/oauth_test.rs`) asserts the connection still
> exists when the Home is told; it fails on the old order.
>
> **Not fixable in code.** Token export is a design guarantee of the public
> API ("Grants are exportable", `docs/plan.md`); limiting it changes the
> client contract. The App Home publish while connected is the Slack app's
> own surface for that connection. Both need policy wording, which is Eric's.

- **Token export hands the raw access token to the product, for every live app.**
  - `services/connect_api/src/main.rs:1398-1412` (`GET /v1/users/{id}/connections/{app}/token`) calls `OAuthService::export` (`services/connect_api/src/domain/oauth.rs:1756-1801`), which checks only that the app is live (`services/connect_api/src/domain/oauth.rs:567-572`). There is no check on `access`, so `gmail` (`access = ["mcp"]`) is exportable too.
  - This is a design guarantee: "Grants are exportable" (`docs/plan.md:20-24`).
  - Once exported, the product uses the token directly at the vendor, with every granted scope. Connect neither sees nor limits that use.
- **Connect uses the Slack bot token on its own.**
  - `services/connect_api/src/slack_home.rs:185-200` publishes the user's App Home on a timer after connects and tool calls.
  - `services/connect_api/src/slack_home.rs:214-230` publishes a "disconnected" Home with the bot token *after* the connection and its tokens were deleted.
  - Neither is a request the product asked for.
- **Revocation at disconnect** is a third use (`services/connect_api/src/domain/oauth.rs:1867-1882`). It is benign and disclosed later in the policy.
- **No other use found.**
  - No background refresh: the only spawned task is the refresh triggered by a request, at `services/connect_api/src/domain/oauth.rs:1974`.
  - No prefetch and no analytics.
  - The scheduled CI job makes "no requests to real vendors" (`.github/workflows/nightly.yml:3-5`).

## 7. No selling, advertising, or AI training

> "We do not sell your data, use it for advertising, or use it to train AI models."

**Verdict: UNVERIFIABLE.** No code contradicts it.

- `services/connect_api/Cargo.toml` and the root `Cargo.toml`: there is no analytics, advertising or LLM dependency.
- `grep -i` for posthog, sentry, segment, mixpanel, openai or anthropic in `services/`, `crates/` and `infra/` finds only vendor names inside comments and tests.
- Code can't prove the business part, which is no sale and no training on data obtained through other channels. A written data-use commitment, or contracts, would.

## 8. Google Limited Use

> "Macro Connect's use and transfer to any other app of information received from Google APIs will adhere to the Google API Services User Data Policy, including the Limited Use requirements."

**Verdict: UNVERIFIABLE.**

- Connect itself transfers Google data only to the authorized product (claims 4, 18).
- Token export (claim 6) gives the product a Google access token, so what happens to Google data next is the product's compliance, not Connect's. `submissions/google.md:310` itself records that Macro's session log and Datadog hold Drive results.
- Proof would take Google's verification outcome, plus the authorized product's own Limited Use posture for tokens it exports.

## 9. Google: minimum access

> "When you connect a Google product, Macro Connect requests only the access that product's tools need"

**Verdict: PARTLY TRUE.**

- Scopes were chosen per tool list (`submissions/google.md:290-305`).
- Several scopes allow more than the tools do:
  - `gmail.modify` allows sending; Google's server "has no send" (`submissions/google.md:296`).
  - `calendar.events` allows deleting events.
  - `drive` allows permanent delete and sharing changes, which no Drive tool does (`services/connect_api/src/mcp/api_connector/google_drive.rs:1-6`).
- Because the token can be exported (claim 6), the full scope is usable by the product beyond the tools.
- "Only what the tools need" is true of the tool design, not of what the requested access permits.

## 10. Google: only when the product asks

> "and reads or changes your data only when the product you authorized ... asks it to on your behalf"

**Verdict: TRUE** (for Connect's own calls).

- Connect calls Google only:
  - in the gateway (`services/connect_api/src/mcp.rs:139-258`),
  - in the API connectors (`services/connect_api/src/mcp/api_connector.rs`),
  - at a refresh triggered by a request (`services/connect_api/src/domain/oauth.rs:1960-1983`),
  - at revoke on disconnect (`services/connect_api/src/domain/oauth.rs:1803-1865`).
- No scheduled job touches Google (`tokio::spawn` sites: `services/connect_api/src/admin.rs:668`, `services/connect_api/src/slack_home.rs:150,191,216`, `services/connect_api/src/domain/oauth.rs:1974`).

## 11. "today, Macro"

> "the product you authorized (today, Macro)"

**Verdict: UNVERIFIABLE.**

- Prod customers sit in encrypted config (`infra/Pulumi.prod.yaml:140`).
- `STATUS.md:26-31` says outside customers run on dev only. Prod sets no `signupDailyLimit` and no `stripeSecretKey` (absent from `infra/Pulumi.prod.yaml`), so self-serve signup is closed on prod (`infra/index.ts:77-80`).
- That points to true. Proof would be a read of prod's `customers` table.

## 12. Google Calendar

> "Google Calendar: your calendars and events, to list, create, and update events;"

**Verdict: PARTLY TRUE.**

- `registry/apps/google_calendar/app.toml:7` requests `calendar.events` and `calendar.readonly`. That matches "your calendars and events".
- The tools are Google's own MCP server's, proxied unfiltered (`services/connect_api/src/mcp.rs:139-258`). `registry/apps/google_calendar/app.toml:3` describes them as including "respond to invites, and find free time", which the policy omits.
- `calendar.events` also allows deleting events, and the token can be exported. Connect controls neither Google's tool set nor what the scope allows.

## 13. Gmail

> "Gmail: your messages, drafts, and labels, to search and read mail, draft replies, and label or trash messages;"

**Verdict: PARTLY TRUE.**

- `registry/apps/gmail/app.toml:7` requests `gmail.modify`.
- `submissions/google.md:296` records that Google's Gmail MCP server has no send tool, so the listed operations match the tools. `registry/apps/gmail/app.toml:3` also lists "mark spam".
- `gmail.modify` itself permits sending mail. The token is exportable to the product (`services/connect_api/src/domain/oauth.rs:1756-1765`), and Connect proxies whatever tools Google adds, with no filter. "Draft replies" is the tool set today, not a limit Connect enforces.

## 14. Google Drive

> "Google Drive: all your files, to search, read, create, copy, edit, move, trash, and restore them, and short-lived copies Google converts to text when you ask to read a PDF, Office file, or image;"

**Verdict: PARTLY TRUE.**

- **Scope.** `registry/apps/google_drive/app.toml:7,16` requests the `drive` scope.
- **Tools match the listed operations.** Drive is Connect's own API connector, with these tools (`services/connect_api/src/mcp/api_connector/google_drive.rs:86-101,997-1003`):
  - search, list and read: `search_files`, `list_files`, `read_file_content`, `download_file_content`;
  - create and copy: `create_file`, `copy_file`;
  - edit: `edit_google_doc`, `update_file`;
  - move: `update_file` with `addParents`/`removeParents`, at `:957-958`;
  - trash and restore: `trash_file`, `restore_file`.
  - No tool calls `files.delete` (`:1-6`).
- **Not listed: sharing data.**
  - `get_file_permissions` (`:204-209,1016-1033`) reads who has access to a file, including other people's email addresses and display names.
  - `FILE_FIELDS` returns owners' email addresses (`:15`).
  - The policy doesn't mention reading sharing permissions or other people's emails.
- **"Short-lived" copies are not guaranteed.** `converted_text` (`:583-607`) creates "Macro Connect temporary copy" in the user's Drive root and deletes it right after export. If the delete fails, the failure is only logged (`:603-605`) and the copy stays in the user's Drive indefinitely. Nothing retries the delete or cleans up later.
- **The scope allows more than the tools.** `drive` also allows permanent delete and sharing changes, and the token can be exported (claim 6).

## 15. Docs and Sheets

> "Google Docs and Sheets: your documents and spreadsheets, to read and edit them;"

**Verdict: TRUE**

- `registry/apps/google_docs/app.toml:7` requests `documents`.
- `registry/apps/google_sheets/app.toml:7` requests `spreadsheets`.
- The descriptions say read and edit (`google_docs/app.toml:3`, `google_sheets/app.toml:3`).
- Note: both scopes also allow creating documents.

## 16. Analytics and Search Console

> "Google Analytics and Search Console: read-only reports for your properties and sites."

**Verdict: TRUE**

- `registry/apps/google_analytics/app.toml:7` requests `analytics.readonly`.
- `registry/apps/google_search_console/app.toml:7` requests `webmasters.readonly`.
- Both are read-only scopes, so no write is possible even with an exported token.

## 17. Completeness of the Google list

> "When you connect a Google product, ... :" followed by the five bullets above.

**Verdict: FALSE.** The list is presented as the Google access Connect has, but eight more Google products are live, and prod holds their OAuth credentials. They were added 2026-11-11, after the policy text.

| Product | Status | Scopes | Prod credentials |
| --- | --- | --- | --- |
| Google Slides | `registry/apps/google_slides/app.toml:11` | `presentations`, read and write (`:7`) | `infra/Pulumi.prod.yaml:80` |
| Google Tasks | `registry/apps/google_tasks/app.toml:10` | `tasks`, read and write (`:7,16`) | `:85` |
| Google Meet | `registry/apps/google_meet/app.toml:10` | `meetings.space.readonly` (`:7`) | `:90` |
| Google Chat | `registry/apps/google_chat/app.toml:15` | `chat.messages`, read and send messages, plus space and membership read (`:7-11`) | `:95` |
| Google Classroom | `registry/apps/google_classroom/app.toml:16` | courses, rosters, coursework, announcements, all read-only (`:7-12`) | `:100` |
| Google Forms | `registry/apps/google_forms/app.toml:14` | `forms.body` (write), `forms.responses.readonly`, and `drive.metadata.readonly`, a restricted scope (`:7-11`) | `:110` |
| YouTube | `registry/apps/youtube/app.toml:13` | `youtube.readonly`, `yt-analytics.readonly` (`:7-10`) | `:115` |
| Google BigQuery | `registry/apps/google_bigquery/app.toml:11` | `bigquery`, read and write (`:7`) | `:120` |

`registry/apps/google_ads` is pending, so it is excluded.

**Resolved 2026-11-17.** The policy now has one bullet per live Google app
(15), each saying what its requested scopes reach, with Forms' Drive metadata
access, Chat's sending, and BigQuery's writes stated. Effective date moved to
2026-11-17. Each bullet carries the app's id and the exact scopes it was
written against, and the test
`privacy_policy_discloses_every_google_app_in_the_catalog`
(`services/connect_api/src/site/test.rs`) fails CI when a live Google app is
missing, extra, or requests different scopes; `a_google_app_the_policy_doesnt_cover_is_caught`
shows it catching each case. The homepage no longer keeps its own list of
Google products. Non-Google apps: the policy names none of them, so it has no
list to fall behind; it now points to `/catalog`, rendered from the registry.

## 18. Google data goes only to the authorized product

> "Data from Google APIs is passed only to the product you authorized, only to provide the features you use in it, and is not sold, used for advertising, or used to develop or train generalized AI or machine learning models."

**Verdict: TRUE** (for Connect's own transfers; the sale/training clause is under claim 7).

- Gateway and connector responses go back only to the authenticated customer: `services/connect_api/src/main.rs:1415-1467` (`customer_auth` on every user route).
- No other outbound destination receives Google data. Outbound clients:
  - `services/connect_api/src/outbound/google_drive.rs`
  - `services/connect_api/src/outbound/google_rest.rs`
  - `services/connect_api/src/outbound/mcp.rs`
  - `services/connect_api/src/outbound/slack.rs`
  - `services/connect_api/src/outbound/stripe.rs` (billing only)
  - `services/connect_api/src/outbound/ses.rs` (admin codes and verification links only)
- "Only to provide the features you use" describes what the product does with the data, which Connect can't check (claim 8).

## 19. No person reads Google data

> "No person at Macro reads it unless you ask us to for support, it is needed for security, or the law requires it."

**Verdict: UNVERIFIABLE.**

- Connect stores no Google content (claim 4), and `/admin` selects no token or content columns (`services/connect_api/src/outbound/admin_store.rs:328-357`).
- People with AWS access can still technically decrypt tokens:
  - The KMS key policy grants admin actions, including `kms:Put*` (policy changes), to the account root (`infra/index.ts:171-193`).
  - Connect runs in Macro's shared AWS account (`CLAUDE.md`, Boundary).
- With a decrypted token, a person could read Google data.
- Proof would take an IAM and KMS access review of the account, CloudTrail `kms:Decrypt` records outside the task role, and a written support and security access process.

## 20. Sharing

> "We share data only with the product you connected the tool to, with the tool itself, and with the infrastructure providers that host the service (Amazon Web Services), or when required by law."

**Verdict: TRUE** (for prod as configured at this commit).

- Outbound destinations in code: vendors (the tools), the authenticated customer (the product), AWS KMS and SES (`services/connect_api/Cargo.toml`: `aws-sdk-kms`, `aws-sdk-sesv2`), and Stripe (`services/connect_api/src/outbound/stripe.rs`).
- No telemetry vendor is configured: no OTLP endpoint in prod (claim 5), and logs go to CloudWatch only (`infra/index.ts:548-555`).
- Caveats:
  - **Stripe.** It receives the customer company's name and billing email (`services/connect_api/src/outbound/stripe.rs:309-313`), not end-user data. It is off on prod because there is no `stripeSecretKey` in `infra/Pulumi.prod.yaml`, but it is live on dev and planned for prod (`STATUS.md:91-93`). Once on, Stripe is a processor this sentence doesn't name.
  - **Tokens go to the product.** Sharing with the product includes the raw OAuth tokens (claim 6), which the policy never says.

## 21. Retention of tokens

> "Tokens are kept while the connection exists."

**Verdict: PARTLY TRUE.**

> **Not fixable in code, 2026-11-18.** Automated RDS backups (14 days on
> prod) and the final snapshot are the database's recovery, by design;
> deleting one user's rows out of a backup isn't possible. The live rows go
> at disconnect (claim 22). Saying so in the policy is wording, Eric's.

- In the live database, `grants` rows go with their connection (`ON DELETE CASCADE`, `create_connect_store.sql:29`).
- Encrypted tokens of deleted connections survive in RDS automated backups for 14 days on prod (`infra/index.ts:333`).
- A final snapshot is kept if the database is deleted (`infra/index.ts:335-336`).
- The grant key that can decrypt them is still live (`infra/index.ts:159-206`).
- `docs/runbooks/restore.md:4,31-33` restores prod snapshots into a scratch stack. That stack cannot decrypt them, because it has its own key (`infra/index.ts:164-166`).

## 22. Disconnect deletes tokens and connection record

> "Disconnecting a tool in the product you use deletes its tokens and connection record."

**Verdict: PARTLY TRUE.**

> **Fixed, 2026-11-18.** Disconnect now deletes, in the same transaction as
> the connection, the user's `connection_tenants`, `customer_app_clients`,
> `oauth_states` and `connect_sessions` rows for that app, live or expired
> (`delete_connection`, `services/connect_api/src/outbound/oauth_store.rs`).
> Test: `disconnect_deletes_everything_the_user_left_with_the_app`
> (`services/connect_api/src/outbound/test.rs`), which fails on the old code.
> Disconnect also asks the vendor to revoke for every live app whose vendor
> has a revocation endpoint, not only Google and Slack: 21 RFC 7009 servers
> (with client authentication), Meta, Dropbox, GitHub, Linear, and Notion's
> API grant at Notion's API, each app's style in `revocation`
> (`docs/catalog.md`); tests in `services/connect_api/src/oauth_test.rs`.
> Live apps with no revocation endpoint at all (Airtable, Calendly, ClickUp,
> HubSpot's MCP server, Supabase, Typeform, among others) still leave the grant
> listed at the vendor.
>
> **Not fixable in code.** `usage_users` keeps the user's identifier per
> billed month: it is the customer's invoice. Logs (30 days) and backups
> (claim 21) are the rest. Saying so in the policy is wording, Eric's.

- **What is deleted:**
  - `services/connect_api/src/outbound/oauth_store.rs:1118-1135` deletes the `connections` rows (the app and its `:api` row) in one transaction.
  - `grants` (`create_connect_store.sql:29`), `slack_bots` (`20261113000000_slack_bots.sql:6`), `tool_calls` and `slack_homes` (`20261113010000_slack_home.sql:7,17`) cascade.
  - It is a hard delete, not a soft one.
- **What is left behind**, keyed by the user's identifier:
  - `connection_tenants`: no foreign key to `connections`, never deleted (`20261111160000_connection_tenants.sql:4-11`; only inserted, at `services/connect_api/src/outbound/oauth_store.rs:550`).
  - `customer_app_clients`, the user's own vendor app secret (`20261104220000_customer_app_clients.sql:3-15`; inserted at `services/connect_api/src/outbound/oauth_store.rs:881`, never deleted on disconnect).
  - `usage_users`, every active month (`20261112000000_customer_billing.sql:26-32`).
  - Expired `connect_sessions` and `oauth_states`. These are purged only lazily, 100 at a time, when a new session is created (`services/connect_api/src/outbound/oauth_store.rs:744-746`).
- Logs (30 days) and backups (14 days) keep the rest; see claims 5 and 21.
- The record itself is deleted, so the narrow claim is true. "Deletes" reads as removing the connection's data, and that is only partly true.

## 23. Google revoke and the shared-authorization exception

> "For Google tools it also asks Google to revoke our access, unless you still have another Google tool connected through the same Google authorization, which that request would cut off too; that access is revoked when you disconnect the last of them."

**Verdict: TRUE**

- Every live Google app has `revocation_url = "https://oauth2.googleapis.com/revoke"` (for example `registry/apps/gmail/app.toml:9`, `registry/apps/google_drive/app.toml:8`).
- `services/connect_api/src/domain/oauth.rs:1836-1852` revokes each deleted grant unless `client_shared`.
- `client_shared` is true when the user has another `active` connection on the same `oauth_client_id` (`services/connect_api/src/outbound/oauth_store.rs:1129`).
- The refresh token is revoked when there is one (`services/connect_api/src/domain/oauth.rs:1878-1880`).
- That the Google apps share one client in practice is recorded at `submissions/google.md:185,355`.
- Edge case: a sibling in `needs_reauth` doesn't count as shared (`status = 'active'` in `:1129`), so its grant is revoked with this one. A user would likely still call that tool "connected".

> **2026-11-18 (Tod):** the check above missed the other half. Google's revoke removes everything the user granted the whole Cloud project, every client in it ([Google](https://developers.google.com/identity/protocols/oauth2/web-server#tokenrevoke)), so it also cut off the same Google account connected through another customer or Connect user, the way a dev Slack disconnect killed connect@'s Slack grants that morning. Fixed: every revocation entry now records `revokes = "token" | "grant"` with its evidence; Google apps ask for `openid` and Connect keeps a SHA-256 of the Google `sub` (`connections.vendor_account`, Slack's `team:user` backfilled the same way); a `grant` revoke waits while any live connection of an app revoking at the same endpoint is the same vendor user, or one Connect can't tell. GitHub now revokes the one token (`/token`), not every consent (`/grant`). The policy's sentence and stored-data list were updated to say so, effective 2026-11-18. Not fixable here: dev and prod are separate databases that share most Google clients, Slack, GitHub and Meta, so a dev disconnect still can't see a prod connection of the same account (docs/test-accounts.md).

## 24. Google unreachable

> "If Google can't be reached, the tokens and record are still deleted and the access stays listed at Google until you remove it there."

**Verdict: TRUE**

- The delete commits before any revoke (`services/connect_api/src/outbound/oauth_store.rs:1131-1133`, then `services/connect_api/src/domain/oauth.rs:1842-1852`).
- A revoke failure is only logged (`:1846-1850`), whether the cause is unreachable, rejected, or a cipher error (`:470-479`).
- The revoke has a 10 s timeout (`services/connect_api/src/outbound/oauth.rs:28,752`).

## 25. Full deletion through support

> "To delete all of your Macro Connect data, email support@macro.com."

**Verdict: UNVERIFIABLE** (material). The repo has no means to do this.

- There is no operator or customer endpoint that deletes a user's data. The operator routes are `services/connect_api/src/main.rs:1468-1504`; there is no delete-user or delete-customer route.
- The customer can delete one connection at a time (`services/connect_api/src/main.rs:1379-1396`), and that leaves the rows listed in claim 22.
- No runbook covers user data deletion: `docs/runbooks/` has `bootstrap.md`, `prod.md` and `restore.md`, none about it.
- `infra/CLAUDE.md` says no one runs the CLI against a deployed database. AWS changes go through Pulumi only (`CLAUDE.md`, Rules).
- So a support request has no documented path to delete `usage_users`, `connection_tenants`, `customer_app_clients`, logs or backups.
- Proof would take a written deletion process with an owner, a tool that does it, and a record of one being done.

## 26. Revoking at the tool

> "You can also revoke access from the tool's own account settings, for example Google Account permissions."

**Verdict: TRUE**

- Nothing in Connect prevents it. After a vendor-side revoke, a refresh fails and the connection is marked `needs_reauth` (`services/connect_api/src/domain/oauth.rs:2051-2057` logs the outcome).
- Note: Connect then keeps the dead encrypted tokens and the record until a disconnect (claim 21).

## 27. Disconnect "in the product you use"

> "Disconnecting a tool in the product you use"

**Verdict: UNVERIFIABLE.**

- The API exists: `DELETE /v1/users/{external_user_id}/connections/{app_id}` (`services/connect_api/src/main.rs:1379-1396`), with `connect_client::delete_connection` at `crates/connect_client/src/lib.rs:362`.
- Slack users also get Connect's own disconnect link (`services/connect_api/src/slack_home.rs:303-308,343-368`).
- Whether Macro's product exposes Disconnect for every app is in Macro's repo, not here. The web SDK `@macro-connect/sdk` listed in `CLAUDE.md` is not in this checkout (no `packages/`).
- Proof would be Macro's UI code, or an end-to-end run of Disconnect from Macro for each app.

## 28. Encryption in transit

> "Tokens are encrypted at rest and in transit."

**Verdict: PARTLY TRUE.**

- **Encrypted:**
  - The public listener is HTTPS with a TLS 1.3/1.2 policy (`infra/index.ts:487-492`), and HTTP redirects to it (`:471-486`).
  - Vendor, KMS and Stripe calls use rustls `reqwest` (root `Cargo.toml`, `reqwest` features).
  - Registry MCP and revocation URLs must be `https` (`crates/connect_registry/src/lib.rs:487,529`).
- **Not encrypted:**
  - The ALB-to-task hop is plain HTTP on port 8080 (`infra/index.ts:461-469`, target group `protocol: 'HTTP'`). Token export responses (`services/connect_api/src/main.rs:1398-1412`) cross it unencrypted, inside the VPC.
- **TLS not enforced on the database connection:**
  - `DATABASE_URL` has no `sslmode` (`infra/index.ts:346`), so sqlx's default `prefer` applies and the client does not require TLS. Encrypted envelopes, not plaintext tokens, travel on that link.
  - Whether RDS forces TLS depends on its parameter group. None is set in `infra/index.ts`, so it is AWS's default and can't be confirmed from the repo.

## 29. Production access

> "Access to production systems is limited to the people who operate the service."

**Verdict: FALSE.**

> **Fixed (the `/admin` part), 2026-11-17, commit `762c9a6b0a557feea2cf58750c1a49c2d7867089`.** `/admin`
> now admits only Connect's operator account (`OPERATOR_EMAIL` in
> `services/connect_api/src/admin.rs`): no code is sent to any other address,
> verify refuses it, and a session stored for any other address is refused.
> Checked live on dev and prod. The AWS part below is unchanged and still
> unverifiable.

- **`/admin` is a production page open to anyone with an @macro.com address.**
  - `ALLOWED_DOMAIN = "macro.com"` (`services/connect_api/src/admin.rs:33`), checked at `:148-163`.
  - Prod turns it on: `CONNECT_ADMIN_EMAIL_FROM` is set on every stack (`infra/index.ts:390`), and `services/connect_api/src/main.rs:1700-1711` mounts admin when it is set.
- **It shows every customer's users.** The `external_user_id`, app, status, connect time and token expiry (`services/connect_api/src/outbound/admin_store.rs:328-357`, rendered at `services/connect_api/src/admin.rs:449-458`). That access goes to every Macro employee, not only the people who operate Connect.
- **The rest of prod is in Macro's shared AWS account** (`CLAUDE.md`, Boundary): CloudWatch logs, RDS, and the KMS key, whose admin is the account root (`infra/index.ts:171-193`). Who holds IAM access there is unverifiable from the repo.
- Proof for the AWS part would be IAM users and roles with access to this account's ECS, RDS, CloudWatch and KMS, and an access review.

## 30. Meta Ads

The policy doesn't name Meta. Its general sections apply.

**Verdict: TRUE (gap noted).** What the general sections say holds for Meta. One thing a reader would expect isn't there.

- **Scopes.** `registry/apps/meta_ads/app.toml:7` requests `ads_mcp_management`, `ads_read`, `ads_management`, `catalog_management`, `business_management`, `pages_show_list` and `instagram_basic`. These include write access to ads, catalogs and business assets. The policy has no per-product list for Meta, so nothing in it contradicts these scopes.
- **Storage and encryption** are the same as every app (claims 2, 3), through Connect's own Meta app: `client_registration = "own_app"` at `:6`, credentials at `infra/Pulumi.prod.yaml:130`.
- **Disconnect does not revoke at Meta.** `registry/apps/meta_ads/app.toml` has no `revocation_url`, so `services/connect_api/src/domain/oauth.rs:1836-1842` skips revocation.
  - Tokens and record are still deleted (claim 22), so "deletes its tokens and connection record" holds. The policy promises revocation only for Google, so nothing it says is false.
  - The Meta grant stays in the user's Meta Business integrations until they remove it there.
  - The same applies to the other 38 live apps that have no `revocation_url` (39 including Meta), for example `registry/apps/github`, `notion` and `hubspot`.
- **Meta's deletion URL points at this policy.** `submissions/meta.md:71-74` gives this page as Meta's "Data deletion instructions URL", relying on claims 22 and 25. Claim 25 has no working process behind it.

## 31. Changes

> "We will post changes here and update the effective date."

**Verdict: PARTLY TRUE.**

- The text hasn't changed since 2026-11-06, and the effective date matches that text.
- The service changed in ways the text now gets wrong, and the page wasn't updated:
  - eight more Google products went live on 2026-11-11 (claim 17);
  - Slack bot tokens and tool-call rows arrived on 2026-11-13 (`20261113000000_slack_bots.sql`, `20261113010000_slack_home.sql`);
  - billing and usage tables arrived on 2026-11-12 (`20261112000000_customer_billing.sql`).
- As a promise about future edits, it is unverifiable.

---

## Findings that need a decision

Most serious first.

1. **Claim 17 (FALSE).** The Google list leaves out eight live Google products. These include write scopes (`chat.messages`, `presentations`, `tasks`, `bigquery`, `forms.body`) and a restricted one (`drive.metadata.readonly`).
2. **Claim 29 (FALSE).** Any @macro.com address can sign in to prod `/admin`, which lists every customer's user identifiers, apps and connect times. The rest of prod sits in Macro's shared AWS account.
3. **Claims 6, 9, 13 (PARTLY TRUE).** Token export hands raw OAuth tokens, for every live app including Gmail, to the product. The product can then use the full scope directly, for example sending mail with `gmail.modify`. The policy describes token use and Google access as if Connect only proxied tool calls.
4. **Claim 25 (UNVERIFIABLE, material).** "Email support@macro.com to delete all your data" has no tool, endpoint or runbook behind it. Meta's data-deletion URL points at this sentence.
5. **Claim 22 (PARTLY TRUE).** After a disconnect these remain: `connection_tenants`, `customer_app_clients`, `usage_users`, and expired session and state rows (purged only lazily), plus logs and backups.
6. **Claim 6 (PARTLY TRUE).** Connect uses the Slack bot token on its own, including after a disconnect, to publish the App Home.
7. **Claim 2 (PARTLY TRUE).** "What we collect" leaves out the Slack bot token and Slack ids, tool-call history, vendor account or tenant, monthly active-user records, and session rows.
8. **Claim 5 (PARTLY TRUE).** Logs also hold customer and connection ids, an unsalted SHA-256 of the user identifier, the Slack team id, Google error text and vendor URLs. Retention (30 days) isn't stated. No traces are kept in prod.
9. **Claim 21 (PARTLY TRUE).** Encrypted tokens survive disconnect for 14 days in RDS backups, and indefinitely in a final snapshot, while the decrypting key stays live.
10. **Claim 14 (PARTLY TRUE).** Drive tools read sharing permissions, including other people's emails, which the policy doesn't list. A temporary converted copy whose delete fails stays in the user's Drive with no retry.
11. **Claim 28 (PARTLY TRUE).** ALB-to-task traffic, including token-export responses, is plain HTTP inside the VPC. Database TLS is not required in config.
12. **Claim 30 (gap).** Meta and 38 other live apps are not revoked at the vendor on disconnect. Only Google's revocation is described.
13. **Claim 12 (PARTLY TRUE).** Calendar's scope and Google's tool set go beyond "list, create, update" (delete, respond to invites).
14. **Claim 31 (PARTLY TRUE).** The service changed on 2026-11-11, 11-12 and 11-13 without the policy or its effective date being updated.
15. **Claim 19 (UNVERIFIABLE).** "No person at Macro reads it": the KMS key's admin is the account root, and there is no access review or written process in the repo.
16. **Claim 20 (caveat).** Stripe becomes an unnamed processor of customer billing data once billing is on in prod.
17. **Claims 8, 11, 27 (UNVERIFIABLE).** These depend on the authorized product: its Limited Use posture for exported tokens, whether Macro is the only prod customer, and a Disconnect control in Macro's UI for every app.
18. **Claim 23 (edge case).** A Google sibling connection in `needs_reauth` is not treated as shared, so a disconnect revokes its grant too.
