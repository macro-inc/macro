# Legacy CRM → Sales

The normal SQLx migration runner copies existing CRM sales data automatically.
There is no operator command, per-team checkpoint table, or separate deployment step.
The migration record and complete copy commit together. Failure rolls everything
back; rerunning completed migrations does not overwrite edits or recreate deleted pipelines.

Each CRM-enabled team with visible companies receives a team-shared **Sales**
pipeline owned by its team owner. Every visible company gets a row, including
Customer, Churned, and unstaged companies. Stage, Owner, and Revenue are copied;
custom stage order, labels, and legacy mappings are preserved in independent
pipeline options. Invalid values or unmappable stages abort the migration.
Hidden companies, disabled CRMs, and private custom properties are not copied.

The later [outcome/currency migration](../../../docs/design/crm-outcome-currency.md)
adds independent Outcome and Revenue currency fields to Sales. Revenue remains
unchanged and is denominated in USD; exact Closed won/lost labels in Stage seed
the initial outcome, while other labels start Open.

Source records and properties remain intact. The migration locks its source
tables while taking the snapshot. Later legacy CRM writes do not update Sales;
Sales is an independent workflow. Company details, contacts, and activity stay
on the linked CRM entities. This does not retarget legacy CRM or AI writers.

The data copy is forward-only: its down migration refuses to erase completion
or user edits. Revert application code without undoing this additive migration.
Column protections reuse the shared database engine used by Forms. Company
cells are non-nullable, single-company references; CRM checks the editor's record
access, without requiring the record and pipeline to belong to the same team.

## Companies' own deal fields → Company deals

Companies stop holding their own Stage, Owner and Revenue: deals live on
pipeline entries. Migration `20261203180632_copy_company_deal_fields.sql`
copies the values companies still hold into one team-shared **Company deals**
pipeline per team, owned by its team owner and shaped as new company pipelines
are (Company, Stage, Outcome, Owner, Revenue, Revenue currency).

- A company's values count as present when a live entry of a company pipeline
  shared with its team (a team grant on the pipeline, as the Sales copy wrote;
  new pipelines are private) already holds them (each value the company has: the Stage label,
  case-insensitively, the Owner and the Revenue amount, in USD or with no
  currency set, since company revenue was kept in dollars). Present companies are
  recorded, not copied. Every other company with a value gets one entry. A team
  whose values all sit in pipelines already gets no pipeline.
- Stage reads as the company record showed it: a customized team's "Deal
  Stage" value, else the system stage through `legacy_stage_ids`, else the
  system label. A value none of those name is copied as no stage. Outcome is
  Won or Lost for a "Closed won" or "Closed lost" stage, else Open; currency is
  USD. A malformed value aborts the migration.
- Hidden companies are skipped, as the Sales copy skipped them. Teams with CRM
  off are included.
- `crm_company_deal_copies` is the ledger: one row per company the copy dealt
  with, naming the entry (`copied` true when the copy wrote it, false when one
  already held the values) and `source_values`, the company's values by
  definition id as the copy read them, and `stage_label`, the Stage label it
  resolved. A company with a ledger row is never considered again, whatever
  happened to its entry since.
- Reruns are safe: the migration copies only companies without a ledger row,
  into the team's live Company deals pipeline (a new one if that was trashed
  or no longer shared with the team),
  appends any stage label the pipeline lacks, and journals the rows so open
  editors reload. A rerun writes the fields the team names Stage, Owner and
  Revenue; when that Revenue has no currency field, the team gets a new
  pipeline instead. A team whose pipeline stays locked for five seconds is skipped
  with a notice and copied by the next run.
- No table is locked. While the deploy rolls out, code still running can write
  these values: a company that had none is copied by the next run, and a value
  the copy already read that changes no longer matches `source_values`, so the
  cleanup keeps it. Row locks only: the companies the copy deals with are
  key-share locked until commit, so none is deleted under the ledger (one a
  writer holds at that moment, being deleted or merged, is skipped and left for
  the next run), and the entries counted as already holding a company's values
  are share-locked team by team, with the select options their cells name, and
  read again, so an edit made in between counts against them and a later one
  waits for the commit. A team whose entries stay busy for five seconds counts
  none of them (a notice names the team) and its companies are copied instead;
  other teams' entries still count. From this release the properties service refuses
  every write of these values, and Reset in CRM settings no longer reaches them
  (the team's default stages moved to `team_crm_settings.default_stages`; the
  "Deal Stage" definition stays unchanged).

The stored values stay until the copy is verified in production. The cleanup
release runs the copy again first, then deletes a company's value only while it
still equals the ledger's `source_values` for that company, and a Stage only
while its option's label is still the ledger's `stage_label`, since renaming a
stage keeps its option id. It must not delete
anything the ledger did not copy: hidden companies, companies with nothing to
copy, and teams and companies skipped on a lock have no ledger row, and a value changed after
the copy no longer matches. The cleanup either copies those values too or keeps
them. It drops the ledger in the same release, and a team's "Deal Stage"
definition only once no value remains under it: deleting a definition deletes
every value it holds, including a hidden company's, a contact's or any other
item's.

On a 10,000-company team (one transaction, 2 million unrelated property rows)
the copy takes 5 to 7 s on a busy local Postgres 14, with or without a GIN
pending list; an idle rerun under 0.4 s. Existing entries are found by reading
each of the teams' company pipelines' Company cells once, so that step follows
the number of entries, not the number of companies.
