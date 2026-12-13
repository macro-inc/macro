# CRM company name re-resolve

A company with no custom name shows the `crm_domain_directory` name of its
primary (earliest) domain. The website resolver fills that name once, the
first time a domain is seen, and never revisits it. Names resolved before the
resolver preferred a site's own name over its page title can still read like
"Welcome to Acme" or "Acme – Tools for builders".
`crm_reresolve_company_names` resolves those names again with today's rules
and stores the reviewed result. A stored name today's rules refuse outright
("Index of /", "Default", a registrar's or web host's name, a menu word, a
bot check, gambling spam) is cleared when the site gives no other, so the
company shows its domain; a domain that spells the word keeps it. A name with
a separator left at one end ("Acme -") or page text around it ("Acme is under
maintenance", "Acme logo", "Acme Facebook page") resolves to the name alone; a
sign-in page, social button or logo whose name is not the domain's is refused.

Start each environment with the 1,000-row pilot and read its numbers before
the full dry run. Every `--execute` needs the
product owner's approval of the dry run's numbers and sample.

## Two steps

1. **Dry run** (the default). Reads the deployment's **read replica** on a
   read-only session (`default_transaction_read_only = on`,
   `statement_timeout = 60s`). It fetches each selected site through the same
   resolver the email workers use, at most `--rate` fetches started a second
   (default 5) and `--concurrency` at once (default 8); a site's resolution
   follows up to five redirects itself, so it can make several requests. It
   writes the changes it would make to a new plan file. It stores nothing: it
   has no write path, its session refuses writes, and it stops before reading
   if the database it reached is not a replica.
2. **Execute**. `--execute --plan <file>...` stores exactly the rows of the
   given plans on the **primary**: a new name, or no name for a cleared row.
   Each row is stored only while the directory row still holds the domain and
   name the dry run saw, so a name that moved since is skipped. Nothing is
   fetched again.

```sh
cargo build -p crm_cli --bin crm_reresolve_company_names
bin=target/debug/crm_reresolve_company_names
plans=$(mktemp -d)        # outside the checkout; plans hold company names
$bin --env dev --plan "$plans/dev-1.jsonl" --batch-size 200 --max-batches 5   # 1,000-row pilot
$bin --env dev --plan "$plans/dev-2.jsonl" --after <nextAfter>                # the rest
$bin --env dev --execute --plan "$plans/dev-1.jsonl" --plan "$plans/dev-2.jsonl"
```

Select `dev` or `prod` explicitly. The CLI reads the `macro-db-<env>` secret
in `us-east-1` and verifies the selected host with the bundled RDS CA; unset
`DATABASE_URL`, `PG*`, `LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*` and
`LOG_SENSITIVE_BODIES` first.

## From outside the VPC

Neither the primaries nor the replicas accept connections from outside the
VPC. Forward a local port through Session Manager to the host the step uses
(the replica, `macro-db-<env>-read-replica`, for a dry run; the primary,
`macro-db-<env>`, for `--execute`) and pass it as `--tunnel-port`. The
certificate is still verified against the RDS hostname, so map that name to
loopback for this one process with `bwrap`, as in the
[shown-inline backfill](email-attachment-shown-inline-backfill.md#from-outside-the-vpc).
With `--tunnel-port` the run refuses to connect unless the hostname resolves
only to loopback.

```sh
env=dev; db=macro-db-$env-read-replica   # macro-db-$env for --execute
host=$(aws rds describe-db-instances --region us-east-1 \
  --db-instance-identifier "$db" --query 'DBInstances[0].Endpoint.Address' --output text)
# start the port forward to "$host" on $port as in the shown-inline runbook, then:
hosts=$(mktemp)
{ cat /etc/hosts; printf '127.0.0.1 %s\n' "$host"; } > "$hosts"
bwrap --dev-bind / / --ro-bind "$hosts" /etc/hosts -- \
  "$bin" --env "$env" --tunnel-port "$port" --plan "$plans/$env-1.jsonl" --max-batches 5
```

The fetches leave from the machine that runs the CLI, not from the email
workers, and the resolver blocks private and loopback addresses as it does in
the service.

A run keeps its database connections from start to end, since a port forward
may not open a new one while the run goes on. If a connection fails and no new
one opens within 30 seconds, the run stops at that database call with exit 1:
resume a dry run with `--after` the reported `nextAfter` and a new plan file,
and run an execute again with the same plans (see below). A query on a port
forward that stops answering waits until Ctrl-C.

## What it selects

Directory rows that are resolved (`enriched_at` set), carry a name that no
Apollo enrichment curated (`apollo_organization_id` unset; dev ran Apollo
enrichment for a while), and are the primary domain of at least one company
with no `custom_name`, in directory id order, `--batch-size` rows a page
(default 200, at most 1000). A domain several teams share is read once.
Custom names live on `crm_companies` and are only checked for absence, never
written; descriptions, icons and enrichment state are never written either. A
site that cannot be fetched, or that gives no usable name under the new rules
(none, no letter or digit, or a control character), keeps its stored name,
unless today's rules refuse that stored name read as a site's own name: then
the row is cleared. A stored name that spells the domain's brand ("Portal" on
`portal.example`) is never cleared. A cleared row keeps `enriched_at`, so
nothing resolves it again, not even a later run after the site comes back up,
and every reader falls back to the domain, as it does for a site that never
gave a name.

## Plan files and the report

A plan file is JSON Lines, one object per change: `directoryId`, `domain`,
`oldName`, `newName` and `kind`; a cleared row has `"newName": null` and kind
`cleared`. The dry run creates it new (never overwriting one), with mode 0600,
and refuses a path inside a git checkout before it does anything else. Rows
wait in memory until their page is done, then the page is written and synced,
so the file only holds whole pages. Ctrl-C drops the page in flight, prints
the summary of the saved pages and exits with 130; resume with `--after` the
reported `nextAfter` and a new plan file. `--execute` accepts several plans,
counts a row two plans hold the same way once, and refuses plans that disagree
on a row, a row whose kind and new name disagree (a clear with a name, a
rename marked `cleared`), and a clear of a name the rules it was built with
accept: make a new dry run after a rule change.

Stdout carries the summary: `selected`, `fetchFailed` and `noName` (rows that
keep their stored name), `unchanged`, `wouldChange`, `wouldClear` and, of
those, `wouldClearAfterFetchFailed` (sites that could not be fetched), the
count of each change kind among the would-change rows, a sample of up to
`--sample` planned rows (default 50, clears included: `new` is null in JSON
and `(cleared)` in text) as masked shapes, `complete` and `nextAfter`;
`--json` prints it as one document. A shape keeps separators and
punctuation, turns each word into `Xx`, `xx` or `9` whatever its length, and
keeps a boilerplate word ("welcome", "home", "official", HTML code names)
only when the new name doesn't use it ("Welcome to Xx Xx -> Xx Xx"), so the
report can be shared. The plan file is the unmasked record; keep it on the
operator's machine.

Change kinds: `html_codes_only`, `case_or_spacing`, `leading_text_cut`
("Welcome to …", "Home - …": boilerplate or text before a separator),
`trailing_text_cut` ("Name – tagline", "Name | Home": text after a
separator) and `other` (anything else, including a cut inside a word or a
name, such as "Acme Labs" to "Acme"; review these in the plan file before
approving). A cleared row has kind `cleared` and is counted in `wouldClear`,
not in the kinds.

`--execute` writes `--batch-size` plan rows per transaction under
`lock_timeout = 2s` and `statement_timeout = 60s`, after the operator types
`yes` to a prompt that counts the renames and clears (or with `--yes` for an
unattended run). Its summary counts `planned`, `renamed`, `cleared` and
`skipped` rows, the `batches` stored, and whether the run is `complete`.
Each batch makes about four round trips to the database, so the connection's
round trip sets the time: 35,000 renames and 1,600 clears (183 batches of 200)
took under a second on a local database of a million directory rows, and 75
seconds through a link with 100 ms of round trip. A larger `--batch-size`
makes fewer batches.

An execute can stop part way: a failed batch, such as a row lock held past
2 s or a dropped port forward, ends it with exit 1, and Ctrl-C ends it at
once. Either way every batch before the one in flight is stored, and that one
whole or not at all. Run the same command with the same plans again; its
prompt still counts every planned row.
A stored row no longer holds its planned old name, so the compare-and-set
leaves it alone and the summary counts it in `skipped`; the rows still to
store count in `renamed` and `cleared`. A row renamed by anyone else since the
dry run is skipped the same way, and a rerun after a complete run stores
nothing and skips every row.

## After executing

The CLI publishes no events, like the resolver's own fills. Fresh reads show
the new names at once, since lists, records, pickers, search and pipelines
join the directory at read time. Open clients pick them up on their next
streamed sync pass, which re-reads every company. A company mention keeps the
name snapshot it was created with in its hover card.

Exit statuses are 0 for success or help, 1 for a failed page or batch, 2 for
invalid arguments, 3 for a refused target, plan path, plan or confirmation,
and 130 for a dry run stopped with Ctrl-C.
