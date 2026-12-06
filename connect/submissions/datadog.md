---
vendor: datadog
apps: [datadog, datadog_us5]
state: drafting
portal: https://docs.datadoghq.com/bits_ai/mcp_server/setup/
account: connect@macro.com
last_contact: 2026-11-16
next_action: Technology Partner application stops at a required company phone number; file it when Eric gives one, to learn whether it lifts the per-org allowlist. Nothing depends on it
next_action_owner: human
due:
---

## Requirements

DCR needs no app. Each customer's org admin adds Connect's exact callback under
Organization Settings, MCP Server, MCP OAuth Redirect URLs. Connect can't do that
for them, so it's `org_setup` in the catalog
([evidence](../docs/catalog.md#org-setup)). Docs:
<https://docs.datadoghq.com/bits_ai/mcp_server/setup/>.

## Global route

Unknown. Datadog's setup page sends vendors adding it to an MCP directory to its
Technology Partner Signup, without saying that lifts the check. Its partner OAuth
page covers integrations, not MCP. The application is unfiled: it requires a
company phone number and none is on file.

## Macro's own org

On US5 (`us5.datadoghq.com`, Macro's CI config), so its users pick US5 under
`datadog` (since 2026-12-04; `datadog_us5` before). It needs an admin to add, under MCP OAuth Redirect URLs, each callback in use: Connect
dev's now, Connect prod's before prod. Each user needs `mcp_read`, which the Standard
Role includes, and MCP Access left on. Write tools stay hidden while the org's MCP
Write Access is off. Nobody has changed that org for this.

## Log

- 2026-11-04: Test org "Macro" on US1 (trial, connect@): consent, tools, and a read
  through the gateway on dev. An unallowlisted callback gets raw JSON
  `invalid_request - Mismatching redirect URI` after login, no way back to Connect.
- 2026-11-04: US5 probed: DCR 201, authorize redirects to login. No consent run.
- 2026-11-16: Connect's own US5 org "Switchboard Check" (Google as connect@, free
  plan, not Macro's real org), dev's and prod's callbacks allowlisted. Consent with
  limited access on dev (Macro dev) and prod (Connect Check); the live check passes
  on both, 37 tools, `search_datadog_dashboards`. Token refresh seen on both 2026-11-16 ~12:35Z. Datadog's tools now
  require a `telemetry.intent` argument on both sites; the check sends one, so US1's
  read is a real search again, not `tools/list`.
- 2026-11-19: dev's US1 grant (consented 2026-11-05 00:22Z) was refused at refresh
  2026-11-19 04:43Z after refreshing fine every ~6 h, last at 2026-11-18 22:34Z;
  no deploy, consent or second refresh in between. Re-consented 04:50Z on the same
  DCR client (51ea5567-…), which worked. Read: Datadog's MCP refresh tokens end
  about 14 days after consent and don't roll with refresh. Not documented for MCP
  (its partner-integration docs say refresh tokens don't expire). Users will have
  to reconnect about every two weeks; Connect marks it `needs_reauth`
  (`vendor_rejected`), which is right. Prediction to confirm: prod's US1 grant
  (2026-11-12 04:21Z) dies ~2026-11-26.
- 2026-11-20 00:34-00:36Z: re-consented early on the same DCR client, before
  the predicted deaths: prod US1, prod and dev US5, and dev US1 again so all
  four share one date. Live check `search_datadog_dashboards` passes on all
  four. Next re-consent by 2026-12-01 ([prod runbook](../docs/runbooks/prod.md),
  "Grants that die on a clock"). The 14-day prediction is unconfirmed on prod:
  nothing was left to die.
- 2026-12-01 16:02-16:04Z: re-consented all four again on schedule (Limited
  access), before the ~12-04 00:34Z deaths. Live check
  `search_datadog_dashboards` passes on all four (dev 16:04Z, prod 16:06Z).
  Next re-consent by 2026-12-12 ([prod runbook](../docs/runbooks/prod.md)).
- 2026-12-04: one `datadog` entry asks the site (US1, US3, US5, EU1, UK1, AP1,
  AP2; all probed that day, DCR, issuer = resource), after a Macro engineer's
  plain "Datadog" connect landed on US1 while Macro's org is on US5.
  `datadog_us5` is `superseded_by = "datadog"`: listings leave it out, its
  connections keep working. Live on dev 16:55Z: US5 picked on the connect page,
  then the US5 org-setup page, then consent (Limited access) on Switchboard
  Check; `search_datadog_dashboards` through `datadog` (37 tools, US5's count).
  dev's older US1 `datadog` grant (no site stored, so legacy US1) and its
  `datadog_us5` grant both still pass. Test connection disconnected after.
