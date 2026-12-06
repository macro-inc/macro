# Decisions

Newest first. Each entry: date, decision, reason, who decided.

## 2026-12-02

- **Autodesk is two catalog entries: `autodesk`, Connect's API connector over
  Autodesk Platform Services, and `autodesk_fusion`, Autodesk's own Fusion
  MCP.** Fusion's MCP and APS use different authorization servers
  (`/mcpauth` and `/authentication/v2`), and Connect exports one token per app
  id, so one entry can't hold both grants. Macro's Fusion import uses
  `autodesk`. (Eric, 2026-12-02: "an API and an MCP on the connect side")

## 2026-11-22

- **The MCP gateway passes the protocol through; it names only what it drops.**
  Every request and response header crosses unless it is on one of two deny
  lists in `crates/connect_gateway/src/inbound/proxy/headers.rs`, each entry with its reason
  (the customer's key and cookies, hop-by-hop and framing, the caller's network
  and origin, trace context, compression, and the vendor's cookies, auth
  challenge, redirects and origin policy). Bodies pass unchanged but for one
  adaptation: an `initialize` at a version without a handshake is asked at
  2025-11-25. The allow lists it replaces made four vendor bugs in three weeks
  (PRs 22, 65, 211, 213), each a header or field the list didn't know; a new
  protocol header now needs no change. `mcp/conformance.rs` holds the gateway to
  the transport spec. (Tod, 2026-11-22)

- **Granola's API through Connect is the user's own Granola key.** Macro's
  Granola sync calls Granola's REST API, which takes only keys users create
  (Business and Enterprise plans) and refuses Granola's OAuth tokens; its token
  exchange is for Granola's own clients ([evidence](research/README.md#granola-rest-api-takes-no-oauth-token)).
  Guarantee 2 allows a key where the vendor has no OAuth. The connect page asks
  for the key before the MCP consent, checks it with one read, and the token
  export returns it; the MCP keeps Granola's OAuth. The key is required, so a
  Granola connection always has both: Pipedream's Granola already needs a key,
  so Macro's Granola users have one. Connect can't revoke a key at Granola;
  disconnecting deletes it here. (Eric, 2026-11-22: "figure out granola API on
  the connect end ... do what needs to be done"; Tod chose the shape)

## 2026-11-18

- **Each customer gets its own OAuth client at vendors whose new consent can
  end the user's older grants.** Cloudflare's workers-oauth-provider revokes a
  user's older grants to the same client on every consent by default, and
  Connect shared one CIMD URL and one DCR client per deployment across every
  customer, so a second customer connecting the same vendor account could
  silently kill the first. Apps with `consent_revokes` now get a client per
  customer (catalog.md); the one collision left, two users of one customer on
  one vendor account, marks the older connection needs_reauth with a reason
  instead of failing later. Old connections keep the shared client. The
  fingerprint alone doesn't decide it: Notion has it and keeps concurrent
  grants. (Tod)

## 2026-11-12

- **Signup asks for an email and nothing else** (Eric, 2026-11-12: "why does
  signup have a company name and redirect origin. make this easy
  frictionless"). `curl -d email=... /v1/signup`, or the one-field page. The
  name defaults to the email, and no redirect origin is needed: a connect
  session without a `redirect_url` ends on Connect's own `/connected` page,
  and an account sets origins (`PATCH /v1/account`) only when it wants its own
  return page. Agents find the call on the homepage and in `/llms.txt`. Still
  no email check, so three limits stand in for one: 5 accounts an hour per
  client IP, 3 a day per email, and the deployment's daily cap; the page has a
  honeypot field. The site has one layout and stylesheet
  (`crates/connect_site/src/render.rs`, `pages/site.css`).

- **The site looks like Macro** (2026-12-03, after Macro's team reported that
  the connect pages looked nothing like Macro's UI). Macro's users reach
  these pages from inside Macro, so `pages/site.css` copies Macro's design
  system: its Macro Dark and Macro Light colors (following the system
  setting), pill buttons and inputs, sentence-case type, and its blue
  accent. The values are copies, since Connect takes nothing from Macro's
  repository; change them when Macro's change. The fonts are Macro's too:
  the Latin cuts of Inter and Roboto Mono that Macro's web app ships, served
  from `/assets/fonts/` (the page policy gains `font-src 'self'`), so the
  pages match Macro off a Mac as well as on one.

- **Signup exists, and is closed unless a deployment opens it.** `POST
  /v1/signup` and the `/signup` page make an account and its first key, up to
  `signupDailyLimit` a day; unset, both answer 404. Dev sets it; prod doesn't,
  and opening it there is Eric's call, after the legal review the plan asks
  for. Nothing checks the email yet. A company that signs itself up is
  `self_serve`: where a consent would run through one of Connect's own OAuth
  apps (an `own_app` app or an API connector), it must first register its own
  client, or the connect session is refused with `own_client_required`. CIMD
  and DCR apps need nothing. The operator clears the flag
  (`PATCH /v1/operator/customers/{id}` `{"self_serve": false}`) for a customer
  allowed onto Connect's apps. (Plan: "default them to their own OAuth apps";
  roadmap M8; Tod chose the shape)

- **A customer registers its own OAuth client per app at
  `/v1/account/clients/{app_id}`.** `PUT` takes the client id and secret
  (stored encrypted, never returned) and answers with the redirect URI to put
  on the vendor's app. New consents by that customer's users go through it;
  the grant remembers its client, so replacing or deleting the registration
  leaves earlier grants refreshing with the client they were made through.
  Only apps Connect would reach through a pre-registered client take one
  (`own_app` apps and API connectors); apps whose account brings the client
  (`tenant.byo`) and CIMD/DCR apps answer `client_not_supported`. (Plan
  guarantee 3; roadmap M8)

## 2026-11-11

- **Outside customers are provisioned through the API.** An operator
  key (`cop_`, hashes in encrypted `operatorKeyHashes` config) creates customers
  and keys at `/v1/operator/*`; customers manage their own account, keys, and
  usage at `/v1/account*`. Every customer-key request is metered per key,
  day, and kind, and each external user seen in a month counts once. No
  website or signup page. Macro is a customer on the same path, key
  unchanged. (Eric asked on a call: "Just all of the API stuff for it, not
  the website yet"; Tod chose the shape and the unit)

## 2026-11-05

- **The demo is gone.** `services/connect_demo`, its AWS resources, and the
  `/admin` sign-in's demo landing are removed. The demo customer stays in the
  database with its 7 anonymous users and 32 connections, owners unknown; its
  key is revoked by migration, because dropping a customer from the seed leaves
  its key working. Supersedes both demo entries below. (Eric asked; Tod chose
  the revocation)

- **CI deploys dev, then prod, on every green commit to `main`.** Nobody has to
  remember to keep them in sync, until there's a release cadence. The CI role can't
  touch shared or stateful infra, so those changes fail closed and go by hand. It
  covers Connect only; turning Connect on for Macro is still Eric's go. (Eric decided;
  Tod chose the shape)

- **The dev demo sits behind the `/admin` sign-in.** Customer keys already keep
  Connect's API to customers, but the public demo spent its own key for anyone
  who opened it, so anyone could connect an account through our OAuth apps on
  dev. No new token: `/demo` takes the same emailed @macro.com code, checked at
  `GET /admin/session` so the demo stays without a database. Supersedes "at
  `/demo` on the dev host" being public below. (Eric asked; Tod chose the shape)

## 2026-11-04

- **API access arrives now, for Macro's importers, in one connect flow.**
  Macro's Linear, Notion, and Jira imports call vendor REST with the exported
  token. MCP-server tokens get 401 there, and Atlassian's MCP client can't ask
  for REST scopes. Own OAuth apps fix REST: an app's `[api]` block declares
  the flow. Linear's MCP server takes that token too, so one consent covers
  both. Notion answers 403 "This token type cannot access Notion MCP" and
  Atlassian refuses it on tool calls, so those two take one link and two vendor
  screens; no single consent can do both until they change that. Rejected:
  importing over MCP tools (Notion's are bounded and plan-gated, Jira's have no
  user list, the importers refuse to truncate); a Connect wrapper serving MCP
  from REST tokens (against the mission). `/token` returns the API grant, so
  Macro changes nothing; the gateway keeps the MCP grant. (Tod)

## 2026-10-31

- **Test consents use separate free workspaces, never Macro's.** Vendors offer
  to join Macro's workspaces because the test account is on `macro.com`;
  joining adds seats and exposes company data
  ([test accounts](test-accounts.md)). (Claude)
- **The demo is a separate Connect customer at `/demo` on the dev host.** It
  uses only `connect_client` and its own customer key, as Macro will, and is
  optional in the stack (`demoCustomerKey`). (Eric asked for a working demo;
  Claude chose the shape)

## 2026-10-30

- **First pass: an entirely independent backend, not wired to Macro.** Connect
  hosts itself (own Pulumi project in `infra`: ECS cluster, ALB, RDS,
  KMS key, Secrets Manager runtime secret; `connect-dev.macro.com` at the host
  root) and is proven with integration tests before Macro integrates. The first
  PR touches none of Macro's deployed services, gateway, deploy pipeline, or
  local stack. Doppler `connect` holds operations credentials only. This
  replaces running on Macro's platform. (Eric)
- **Connect's RDS runs PostgreSQL 17** on `db.t4g.micro` (dev) and
  `db.t4g.small` (prod). Reason: AWS documents those classes for 17, and
  Connect needs nothing from 18. (Claude, answering the T013 builder)
- **Build in vertical slices.** First slice: a dev deploy with a few apps that
  pass a real connect, refresh, and tool call; an app is `live` only after it
  passes conformance, the rest stay `pending`. Infra is provisioned with
  Pulumi, including Connect's own small RDS instance. (Eric)
- **Connect uses runtime-checked SQLx queries,** each exercised by a
  `#[tokio::test]` with Connect's migrations on `template0`, instead of Macro's
  workspace query cache. Reason: Connect has its own database; one
  `DATABASE_URL` cannot serve both at compile time. (Claude)
- **Generated Cargo artifacts are accepted in Connect changes:** hakari adds
  `workspace-hack` to Connect crates and updates `Cargo.lock` and the
  dependency closures. The boundary check exempts `workspace-hack`. (Claude,
  answering the T002 builder)
- **Planner and builder:** Claude Opus 5.5 plans, dispatches, and reviews;
  GPT-6-Sol on the Fast tier (Codex CLI) builds, one task spec per worktree.
  Process in [`building.md`](building.md). (Eric)
- **v1 reuses Macro's existing GitHub and Slack OAuth apps;** Macro Connect
  registers its own later. Their client secrets go into encrypted Connect
  Pulumi config when those apps become live. Connect never reads Macro's
  projects at runtime. Reason: those apps work today; owning them is not on
  the week-one path. (Eric)
- **Microsoft is excluded** from v1. Reason: its MCP servers need Agent 365
  and Copilot licences per user. (Eric)
- **The 451 connections with no first-party MCP are removed at cutover.**
  (Eric)
- **Google is punted:** no Google submission for now; Google connections stay
  on Pipedream, so Pipedream is not cancelled until Google moves. (Eric)
  Superseded for flagged users: Google has been live on Connect's own client
  since 2026-11-03, in testing mode. See the next entry.
- **The `macro-connect` flag is per user and Connect-only; no per-app switch.**
  A user behind it has what Connect has and nothing from Pipedream ("Don't do
  half Pipedream, half Macro Connect"). The flag stays on the Experimental
  Features cohort, and there is no rollout plan: nobody edits or widens it
  without Eric's order. (Eric)
- **Doppler project `connect` exists;** the `connect@macro.com` account
  credentials are `CONNECT_ACCOUNT_EMAIL` and `CONNECT_ACCOUNT_PASSWORD` in
  `prd`. (Eric)
- **Submission records live in `connect/submissions/`** as one Markdown file
  per vendor with tracker frontmatter. Reason: git history audits every change
  and any agent can read them without new infrastructure. (Claude)
- **Macro Connect is its own product in `connect/`, separated as if it were
  another repository**, enforced by ast-grep and a Cargo dependency check.
  Macro consumes it through `connect_client` and `@macro-connect/sdk` only.
  Reason: it will serve other companies; Macro must be an ordinary customer.
  (Eric)
- **The registry lives in Connect, not Macro.** The prototype that put an app
  table in Macro's `mcp_client` (branch `eric/macro-connect-registry`) is
  superseded; mine it for the per-app data and the Linear scope note, then
  delete the branch. (Eric)
- **v1 is MCP only.** Each catalog entry is labelled `MCP` or `MCP + API`; v1
  ships `MCP`. Apps without a first-party MCP server are not in the catalog.
  Reason: Pipedream's wrappers over vendor APIs are the low-quality part of its
  catalog. (Eric)
- **Week-one goal is Macro's own users.** Other companies as customers come
  after. (Eric)
- **Gmail, Drive, and Chat stay on Pipedream until the CASA assessment
  passes**, rather than going through a bridge vendor. (Eric)
- **Eric is the human for attestations, contracts, and the human queue** until
  someone else is named. (Eric)
- **Submission management is agent-run.** Agents read vendor requirements,
  write and file submissions, correspond with reviewers, and track state; the
  human only clears the human queue. (Eric)
- **Catalog entries carry `id`, `name`, `description`, `icon`.** Icons are
  SVGs committed next to `app.toml`; descriptions are written from the
  server's own tool list. (Eric, Claude)
- **Slack connects through the workspace's own internal app until Connect's app
  is on the Marketplace.** Slack refuses unlisted apps on MCP outside their home
  workspace and Connect is under the listing bar. Guarantee 3 already lets a
  customer bring its own app. (Tod, 2026-11-04)
- **Google Drive is an API connector: Connect's own MCP server over Google's
  regular Drive API.** Google's Drive MCP server is Developer Preview, whose term
  (iv) bars users outside Macro until GA or Google's permission, and there is no
  date. The REST API is GA. This reverses "every connector is the vendor's own
  MCP server" for Drive only: the catalog records `connector = "api"`, and
  customers get both the MCP and the API. The other Google Workspace entries
  keep the Preview servers and the term problem. (Eric, 2026-11-05)
- **Google apps ask for `openid`, so a disconnect can tell which Google user a
  connection is.** Google's revoke removes the user's whole grant to the Cloud
  project; without a user id, one customer's disconnect kills the same Google
  account everywhere, and Google's tokeninfo names no user without `openid`
  (checked on dev 2026-11-18). Non-sensitive scope, no resubmission, no forced
  re-consent: `openid` doesn't count toward a grant being current. (Eric,
  2026-11-18: "yes do it")
