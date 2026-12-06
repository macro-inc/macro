# Macro Connect

OAuth access to vendors' own MCP servers, sold as a service; Macro is its
first customer. Imported from `macro-inc/macro-connect`, which keeps the
history and the demo videos. The commit each import took is in
`connect/tooling/import/<mode>/UPSTREAM`; the code was imported once and only
`records` re-runs ([history and drift](docs/monorepo.md#history-and-drift)).

## Start here

- [STATUS.md](STATUS.md), the [plan](docs/plan.md), the
  [roadmap](docs/roadmap.md) and [decisions](docs/decisions.md).
- How agents operate it: [agent rules](docs/agent-rules.md). Skills:
  `connect-pm`, `connect-add-app`, `connect-submission`, `connect-live-check`.

## Map

| Path | Contents |
| --- | --- |
| `crates/connect_*`, `services/connect_service` | The service (binary `connect_api`), registry, client, mock vendors, runner |
| `infra/stacks/macro-connect` | Its own Pulumi project, stacks `dev`, `prod`, `restore` |
| `connect/docs`, `connect/submissions` | Specs, runbooks, research; one record per vendor app |
| `connect/tasks`, `connect/audits` | History: paths in them are macro-connect's old layout |
| `connect/tooling` | Local stack, checks, Connect's browser, the import script |

## Boundary

- Connect crates may use Macro's platform crates, never its product crates or
  `macro_db_client`; Macro crates use only `connect_client`.
- Own database and migrations, Pulumi stack, ALB and runtime secret (composed
  by Pulumi, not Doppler). Vendor hosts come from the registry and
  `CONNECT_PUBLIC_URL` from config, not `macro_service_urls`.
- Frozen: routes, status and error codes, `connect_client::wire`, the schema
  and migration history, config key names, the container name, and the
  `grant refresh` log messages ([details](docs/monorepo.md#crates)), apart
  from pricing and payment, which the port leaves out
  ([details](docs/monorepo.md#no-pricing-or-payment)).

## Records

- Until cutover, the import script owns every file listed in
  `connect/tooling/import/records/MANIFEST`: change them in macro-connect.
- Records are operations logs and may cite vendor tickets and mail. People
  other than Eric, Macro staff and vendor contacts alike, appear by role,
  never by name (the import's `redact.tsv` and `denylist.txt` enforce it);
  addresses written `support at vendor.com` (`tooling/pii/scan.py` rejects
  others).
- The move's decisions and PR landing order: [monorepo](docs/monorepo.md);
  cutover: [runbook](docs/runbooks/monorepo-cutover.md).
