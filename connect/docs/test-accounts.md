# Test accounts

Real consents run in Connect's browser as `connect@macro.com`, signing in to
each vendor with Google. Each vendor gets its own free test workspace or
organization created by that account.

- Never join Macro's own workspaces: vendors offer them because the account
  is on `macro.com`, and joining adds a member (often a paid seat) and grants
  Connect access to company data. Choose "create new workspace" and turn off
  domain auto-join.
- Grant the narrowest access the consent screen offers (read-only where it
  is a choice), and call only read tools in checks.
- Slack gives one user token per Slack user, app and workspace, and dev and
  prod share Connect's Slack app, so every connect@ Slack connection, any
  customer, any Connect user, either deployment, holds the same token.
  Disconnecting one revokes it unless that deployment still has another
  connection of the same Slack user (dev can't see prod's). A disconnect test
  uses a different Slack user, or re-consents connect@ on dev and on prod
  (both the Macro and the live check customers) right after.
- Google's revoke takes every grant connect@'s Google account gave the Cloud
  project, and dev and prod share it (and all Google clients but prod
  Drive's), as GitHub and Meta share their apps. Within one deployment a
  disconnect leaves the grant while another live connection is the same
  vendor account (connect/docs/catalog.md `revokes`), but dev can't see prod, so dev
  never sends these revokes (`wholeGrantsSharedWith: prod`, since
  2026-11-18). A prod disconnect test still ends connect@'s dev grants: run
  it only while connect@'s other prod connections are live (they hold the
  grant), never on the last one, and re-consent dev after if it revoked. A
  lone revoke needs another account; Google's behavior was shown on OAuth
  Playground's client instead (revoking one refresh token ends the user's
  others on that client, 2026-11-18).

- A consent test at a `consent_revokes` vendor (connect/docs/catalog.md) can end
  connect@'s older grants to the same client. Use a throwaway customer (its
  own client) or a vendor user the live check doesn't read, never a second
  connect@ consent on the live check's or Macro's customer.

Accounts for apps cut from the catalog stay listed: they still exist, and
the app can come back.

| App | Test workspace | Created |
| --- | --- | --- |
| Linear | workspace "Macro Connect Test" (`linear.app/macro-connect-test`, EU region, domain access off) | 2026-10-31 |
| Notion | personal space "connect macro's Space" (Free) | 2026-10-31 |
| Notion (second user) | `connect+notion-wop@macro.com`, name Eric Hayes, its own personal space (Free), signed up by email code; for tests that need a Notion user other than connect@'s (the dev live check reads connect@'s) | 2026-11-18 |
| PostHog | organization "Macro Connect Test", US Cloud | 2026-10-31 |
| Sentry | organization `macro-connect-test`, US | 2026-10-31 |
| Coda (Superhuman Docs) | workspace "Macro Connect Test" (Free). connect@ is also an Editor in Macro's "macro.com" workspace from domain auto-join and can't leave it as a non-admin, so consents pick Limited access, "Entire workspace: Macro Connect Test" in the picker, and Read and write (Read-only tokens 500) | 2026-11-03 |
| Supabase | organization "Macro Connect Test" (Free), signed in with GitHub `connect-tod`; Supabase username `connect-macro` | 2026-11-03 |
| Attio | workspace "Macro Connect Test" (`app.attio.com/macro-connect-test`), signed in with Google; mailbox sync skipped | 2026-11-03 |
| Webflow | workspace "Macro Connect Test" (`macro-connect-test`, no sites; renamed from "Tod's Workspace" 2026-11-03), signed in with GitHub `connect-tod`; consent grants read scopes only, plus the required "Edit designs on your behalf" | 2026-11-03 |
| Apollo | its own new team (free), signed up with Google; AI onboarding skipped | 2026-11-03 |
| Cloudflare | "Connect@macro.com's Account" (Free, no zones), signed up with Google | 2026-11-03 |
| Quo | workspace "Macro" (1 member, no number), signed up with Google; onboarding stops at SMS verification, which the MCP consent does not need | 2026-11-03 |
| monday.com | account `macro743415` (Pro trial, no card, 1 member; profile says "Connect Macro"), signed up with Google; no Macro workspace offered, sales consultation skipped | 2026-11-04 |
| Apify | personal account "connect", signed up with Google | 2026-11-04 |
| Typeform | account "connect" (owner), signed up with Google; marketing and enrichment switches left off | 2026-11-04 |
| Pipedrive | developer sandbox company "Eric - Sandbox" (`eric-sandbox10.pipedrive.com`), signed up by email with `CONNECT_PIPEDRIVE_PASSWORD`; inactive sandboxes get deleted after six months with no live app | 2026-11-04 |
| Grafana | Grafana Cloud trial stack `sprysushi2415.grafana.net`, signed up with Google; no card, drops to the free plan when the 14-day trial ends | 2026-11-04 |
| Datadog | org "Macro" on US1 (free plan since 2026-11-12, when its 14-day trial was six days from ending; 1 user, no hosts; not Macro's real org), dev's and prod's callbacks allowlisted in the org's MCP settings | 2026-11-04 |
| Datadog US5 | org "Switchboard Check" on US5 (`us5.datadoghq.com`, created 2026-11-16 with Google as connect@, free plan since that day; 1 user, no hosts; not Macro's real org), dev's and prod's callbacks allowlisted in the org's MCP settings | 2026-11-16 |
| Klaviyo | account "Macro" (free, no contacts, email channel only), Google login after a 2Captcha reCAPTCHA on `/login`; onboarding took Connect's phone (no SMS sent) and Macro's public address | 2026-11-11 |
| Float | team "Macro" at `macro.float.com`, Account Owner, email sign-up as Eric Hayes with `CONNECT_FLOAT_PASSWORD`; 30-day Pro trial from 2026-11-16, no card, ends ~2026-12-16 | 2026-11-16 |
| Vercel | team `connect-5760` (Hobby, no card, no projects), Google sign-in; SMS verification with Connect's SMS number; Vercel asks for an emailed code on consent | 2026-11-11 |
| Exa | team "connect macro's Personal", Google sign-in on `auth.exa.ai` after a 2Captcha Turnstile (action and cData sent); `dashboard.exa.ai` sits behind a Vercel checkpoint | 2026-11-11 |
| HighLevel | Marketplace developer test agency (free, expires 2027-05-12), sub-account "Macro Connect Test"; email login at `app.leadconnectorhq.com` with an emailed code | 2026-11-12 |
| Wispr Flow | connect@ with Google at `wisprflow.ai/login`, web only (no desktop app, so no meetings or notes; tools answer empty); trial plan | 2026-12-04 |
| Zendesk | account `d3v-macroconnect.zendesk.com` (was `macro-10283` until 2026-11-13; sponsored since the 2026-11-13 request: Suite Enterprise, 5 agents, $0/month, 1-year term, read 2026-11-16), connect@ is the admin, email and password sign-in plus an emailed code. Local client `zdg-macro-connect` (confidential, dev and prod callbacks, scopes read write) is the one sent for global conversion. OAuth client `macro_connect_test` (confidential, dev's and prod's callbacks since 2026-11-16) and External AI connection "Macro Connect" on it, admins only; External AI early access terms accepted (they survived the rename) | 2026-11-13 |
| Stripe | sandbox "New business" (`acct_1UamYd7OdsxI50w0`, test data only) under account `acct_1UaoB073Rl10x1tz`, signed in with Google; consents pick Sandboxes → New business and Read. Never the live account (not activated; go-live is Eric's) | 2026-11-12 |

OAuth apps for API access, created 2026-11-04 by connect@: Linear "Macro
Connect" in the test workspace (public), Atlassian "Macro Connect" (sharing with
anyone), Notion connection "Macro Connect" (public). Credentials in Doppler
`connect/prd`: `LINEAR_*`, `ATLASSIAN_*`, `NOTION_CLIENT_*`.

The dev integration customer's key is `CONNECT_IT_CUSTOMER_KEY`, in Doppler
`connect/dev`. `CONNECT_DEMO_CUSTOMER_KEY` there is dead: the key was revoked
when the demo came down on 2026-11-05.

Dialpad: none. connect@macro.com's Google sign-in maps to Macro's real Dialpad
office ("existing office at macro.com"), so no test company can be made on
that address (2026-11-11).
