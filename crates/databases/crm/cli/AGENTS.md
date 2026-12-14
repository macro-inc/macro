# crm_cli

Operator binaries for the CRM family. Family guide: [`crm`](../AGENTS.md).

`crm_reresolve_company_names` re-resolves the automatic names (directory
names of companies with no custom name) through the email workers' website
resolver. A dry run reads the replica and writes a plan file; `--execute`
stores exactly a reviewed plan. Operators run it; agents never run
`--execute` against hosted dev or prod. Procedure:
[runbook](../../../../docs/runbooks/crm-company-name-reresolve.md).

## Gotchas

- Database only: no events, like the resolver's own fills. Readers join the
  directory at read time and streamed sync re-reads companies each pass.
- Plan files hold company names and domains: mode 0600, outside any
  checkout, never pasted. Reports show masked shapes only.
- The website fetcher logs URLs; the log filter keeps only this binary's and
  the resolver adapter's events. Keep that filter global, not per layer.
- The write is compare-and-set on the planned domain and old name; a moved
  row is skipped. Apollo-curated names are never selected.
- Connection and AWS setup come from [`macro_db_operator`](../../../macro_db/macro_db_operator/AGENTS.md).
- The pool keeps its connections until the run ends (no `max_lifetime` or
  `idle_timeout`): a port forward may not open another mid-run.

## Checks

- `just rust-test -p crm_cli` (local MacroDB).
