# Macro Connect plan

Macro Connect gives products first-party access to their users' tools: it
connects users to each vendor's own MCP server over the vendor's OAuth, through
OAuth apps Macro Connect owns and operates. Macro is its first customer; it
replaces Pipedream Connect, which charges Macro $2 per user per month, owns the
OAuth grants, and often falls back to API keys or its own API wrappers.

Current state lives in [`../STATUS.md`](../STATUS.md); decisions and their
reasons in [`decisions.md`](decisions.md).

## Guarantees

1. **First-party, and labelled.** A connector is the vendor's own MCP server,
   unless Eric names it an API connector: Connect's own MCP server over the
   vendor's regular API. The catalog says which (`connector`); a wrapper is
   never presented as the vendor's MCP.
2. **OAuth whenever the vendor offers it.** API keys only for vendors with no
   OAuth (Anthropic, OpenAI, Cursor, Firecrawl, Telegram), or no OAuth for
   their API (Granola: OAuth for its MCP, the user's key for its API).
3. **Customers own their users.** Grants are exportable; a customer can bring
   its own OAuth app for any vendor.
4. **Honest labels.** The catalog says, per connector, `MCP`, `MCP + API`, or
   API connector. An API connector gives customers both: its MCP through the
   gateway, and the vendor's API with an exported token.

## Scope

**v1 (week one): Macro's own users, MCP only.** Every Macro user connects
through Macro Connect for the apps people actually use or want, not every
Pipedream connector ([keep or cut](catalog.md#keep-or-cut-2026-11-04)). A flag
puts a user on
Connect alone; it stays on the Experimental Features cohort. Pipedream stays
for everyone else, and is cancelled once those apps have moved.
[Flag decision](decisions.md).

**Google Drive comes first (Eric, 2026-11-04), as an API connector (Eric,
2026-11-05).** Google's Drive MCP server is Developer Preview, whose terms bar end
users outside Macro's company until GA or Google's permission, so Connect serves
Drive's MCP itself over the regular Drive API, labelled as such. Verification and
CASA still stand before Macro's users can have it. Google's other Workspace servers
(Gmail, Calendar, Docs, Sheets) stay under the Preview term. Until those clear, these
apps stay on Pipedream, so Pipedream can't be cancelled.
[Gates](../submissions/google.md#can-macros-users-get-drive).

**Later:** other companies as customers
(their own OAuth apps and a signup page; provisioning, keys, and metering
are in the API since 2026-11-11), a public catalog
site, and marketing. Marketing and any public social presence start only on
Eric's explicit go; Macro leaving Pipedream and another company signing up don't
unlock them. Once he says go: the public catalog site first, then an X account
with organic posts; paid X only if organic brings signups; no Meta ads.

Out of scope for v1: apps with no first-party MCP server. At the 2026-10-30
measurement they held 451 of Macro's 4,057 Pipedream connections (LinkedIn,
Spotify, Google Forms, YouTube, Pinterest, QuickBooks, API-key apps, and
Microsoft, whose MCP servers need Agent 365 licences). They stay on Pipedream
until cutover, then are removed. So do the apps cut from the catalog.

## Product boundary

Macro Connect lives in `connect/` but is built as if it were its own
repository; see [`../AGENTS.md`](../AGENTS.md#boundary). Macro integrates
through Macro Connect's public surface only, the way any customer would:

- Rust: the `connect_client` crate.
- Web: the `@macro-connect/sdk` package (catalog and the hosted connect flow).

Macro's own `mcp_client` keeps serving custom MCP servers a user adds by URL;
the Pipedream integration (`pipedream_mcp`) is replaced by an adapter over
`connect_client` behind the same ports.

## Architecture

| Part | Where | Does |
| --- | --- | --- |
| Registry | `crates/connect_registry/apps/<id>/` | One directory per app: `app.toml` (name, description, MCP URL, access, client registration, scopes, Pipedream slugs it replaces) and `icon.svg`. Source of truth for the catalog. |
| Connect API | `services/connect_service` | Catalog, connect flow (authorize, callback), per-user and customer-wide paginated connection lists, complete paginated user list, customer connection summary, delete, token export. Its own Postgres database and Secrets Manager runtime secret. |
| Hosting | `infra` | Its own Pulumi project: ECS cluster, ALB and certificate (`connect.dev.macro.com`), RDS, KMS key, Secrets Manager. Touches nothing of Macro's but one DNS record. |
| MCP gateway | in `connect_api` | Per-connection MCP endpoint: injects the vendor token, refreshes it, forwards to the vendor's server. Customers call this, as Macro called Pipedream's remote MCP. |
| OAuth client | `crates/` | Client registration in order: CIMD, DCR, then Macro Connect's own OAuth app. Ported from Macro's `mcp_client`, which already does all three. |
| Token store | `connect_api` database | Grants stored as KMS ciphertext bound to the connection (Macro rule CS-72). |
| Ops agents | `.agents/skills/connect-*` | Probing, conformance, catalog authoring, submissions, project management. |

Client registration per app comes from probing the server, never from docs
alone: [`probing.md`](probing.md).

## Week one

The 2026-11-06 target is dropped (2026-11-04): no date now, the product needs
more work before prod. Vendor reviews run in parallel from day 1 and are the long
pole; engineering does not wait on them.

Revised 2026-10-30 (see [decisions](decisions.md)): build in vertical slices.

1. **Independent backend** (first PR): Connect deployed on its own to
   `connect.dev.macro.com`, proven by integration tests that run against the
   local compose stack and the dev deploy: catalog, customer keys, connect
   flow, refresh, and MCP gateway, with real vendors for the live apps.
2. **Macro integration**: Macro uses Connect through `connect_client` behind
   `pipedream_mcp`'s ports and a flag ([T010](../tasks/T010-macro-adapter.md)).
3. **Migration**: reconnect prompts, then remove Pipedream per app.

The day plan below predates the revision; its order still holds within each
slice.

| Day | Engineering | Vendors and operations |
| --- | --- | --- |
| 1 | Boundary checks (ast-grep, Cargo dependency check). Registry format; generate entries from [`research/vendor-auth.csv`](research/vendor-auth.csv). `connect_api` skeleton and database. | File every submission: [`../submissions/`](../submissions/). Create `connect@macro.com`, the Macro Connect landing, privacy, and terms pages. |
| 2 | Catalog endpoint. Connect flow with CIMD, DCR, and own-app registration. Encrypted token store. | Test accounts for the top 20 apps. |
| 3 | MCP gateway with token refresh. Conformance test per app: connect, refresh, list tools, one read-only call. | Prober and conformance runs scheduled nightly. |
| 4 | `connect_client` and `@macro-connect/sdk`. Macro adapter replacing `pipedream_mcp`; Macro web catalog and connect flow on the SDK. | Answer reviewer mail same day. |
| 5 | Deploy `connect_api` (needs the human's approval). Macro behind a feature flag, on the Experimental Features cohort. | |
| 6-7 | Reconnect prompts; delete each user's Pipedream account once they reconnect. | Daily human queue. |

After week one: the marketplace apps people want (Zoom, Xero) as reviews pass, and
Google past its 100 test users: verification plus CASA for Drive, and GA or
Google's permission under its Preview terms for the MCP servers. Microsoft is excluded.

## Coverage at launch

From [`research/vendor-auth.csv`](research/vendor-auth.csv) (Pipedream
connections, 2026-10-30):

| Group | Connections | Path |
| --- | ---: | --- |
| Google: Drive as an API connector, the rest first-party MCP | 1,570 | Works for listed test users (100 at most). Drive for other users needs [verification and CASA](../submissions/google.md#can-macros-users-get-drive); the others also need GA or Google's permission under its Preview terms. They stay on Pipedream until then |
| Server registers our client (CIMD or DCR) | 852 | Live |
| Connect's own OAuth app (GitHub, Linear, Slack, Dropbox) | 775 | Live |
| Kept, behind a vendor gate (HubSpot, Figma, Asana, Discord, Shopify, Vercel) | 134 | As approved |
| Cut from the catalog: too little use, nobody asked | 107 | Removed at cutover |
| No first-party MCP, or Microsoft (excluded: needs Agent 365 licences) | 451 | Removed at cutover (confirmed) |
| Not in the catalog, mostly one to a few connections each | 168 | [Wanted ones are next work](catalog.md#wanted-not-in-the-catalog) (Zoom, Google Tasks, Xero); the rest removed at cutover |

Mercury, Meta Ads, and Dialpad had no Pipedream connections and are
in the catalog because people asked. Why each app stays or goes:
[`catalog.md`](catalog.md#keep-or-cut-2026-11-04).

Users who connected through Pipedream's own OAuth apps must reconnect;
Pipedream does not export those grants.

## What Pipedream is, read 2026-12-04

Read from Pipedream's public registry (github.com/PipedreamHQ/pipedream), its
docs, and Macro's integration code. The registry is under the Pipedream Source
Available License 1.0, which bars commercial and competing use: **read it for
facts and design, never copy, port, or derive code from it.** Connectors are
built from each vendor's own docs.

- **Closed where it's hard.** OAuth clients, scopes, refresh, credential
  storage, and each app's auth fields live on Pipedream's closed platform. The
  public registry is ~3,300 app files and ~11,900 actions that call vendor
  APIs with the token they're handed.
- **Wide and thin.** 1,382 apps have no actions; 1,281 have nothing but an auth
  record. Depth is in about a hundred apps. Breadth is not what Connect lacks.
- **Untested.** Two test files in the registry. Quality is lint, a version-bump
  gate, and review. Connect's rule stands: an app is live only after a real
  consent and a real read, and stays on the scheduled live check.
- **Its MCP is wrappers.** Tools are generated from registry actions; tool
  annotations were bulk-generated by LLMs and are now required by lint. Our API
  connectors annotate every tool too; keep that a rule. Descriptions written
  for a model (when to use it, which tool finds its ids, what comes back) are
  the right shape for ours.
- **The grant is theirs.** With Pipedream's OAuth client the customer can't read
  the tokens; deleting an account doesn't revoke it at the vendor; health
  (`healthy`, `dead`) exists but nothing tells the customer when it changes.
  Connect's guarantee 3 is the difference, plus `needs_reauth`.
- **An aggregator is a target.** Pipedream took its service down on 2026-12-03
  after a breach that exposed some customers' end-user API keys. Connect holds
  the same kind of data: per-connection KMS binding, no logged bodies, and
  minimum scopes are part of the product.

What Macro still gets only from Pipedream, and Connect must answer before
cutover: the app directory Macro browses (search, icons, categories); a tool
list for an app the user hasn't connected, with a connect link on call; and,
on the API route, byte downloads and the vendor account's identity (Drive and
Attio imports). Open questions and the full read: the Macro doc "How
Pipedream works, and what it means for Connect" in the Macro Connect project.

## Risks

- **Google's Preview terms.** Gmail, Calendar, Docs, and Sheets can't reach users
  outside Macro's company before GA or Google's permission. No date from Google.
  Drive escaped this as an API connector, and it files and publishes on
  `macro-connect-drive` alone. Publishing is per project, so `macro-connect`,
  holding Gmail, Calendar, Docs, and Sheets, never publishes while they're on Preview.
- **Vendor review time.** Google CASA takes weeks to months; marketplace
  reviews take weeks. Mitigation: file on day 1, ask for the narrowest scopes,
  answer reviewers the same day.
- **Serving other companies' users through our OAuth apps.** Google Limited
  Use, Slack, and LinkedIn terms restrict passing user data to third parties.
  Before external customers: legal review, and default them to their own OAuth
  apps.
- **Reconnect churn.** Every migrated user signs in again per app.
- **Human-only steps.** Legal attestations, identity checks, payments, 2FA,
  CAPTCHAs, and deploys need a person; the human queue batches them daily.
