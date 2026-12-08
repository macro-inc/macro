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

Deals live on pipeline entries. The original additive copy,
`20261203180632_copy_company_deal_fields.sql`, recorded visible companies in
`crm_company_deal_copies` and left archived or contended companies alone. Its
SQL is immutable. The follow-up migrations install the scoped copy operation
and retry visible companies in committed batches of 100.

A company's values count as present when a live company-pipeline entry shared
with its team already holds every value it showed: Stage by label, ignoring
case/outer whitespace; Owner; and Revenue in USD (or without a currency set).
Otherwise a new entry is appended to the team's Company deals pipeline. Existing
entries are never overwritten. The pointer in `crm_company_deal_copy_pipelines`
finds that pipeline by team without scanning all the team's copied companies.
A trashed, private or incompatible pipeline is replaced by a new copy pipeline.

The ledger records the exact source values and resolved stage label. Repeating
the same snapshot does nothing, even if a user edited or deleted its pipeline
entry afterwards. A legacy write made after the snapshot records a matching
live team-shared entry, or appends a new entry if none matches, and updates the
ledger; the previous entry stays unchanged. Stage resolution follows
the original company's customized stage, legacy mapping and label fallback.
Outcome is Won/Lost for Closed won/lost, otherwise Open; currency is USD.

Archived values are **not** put into a team-shared pipeline while archived:
pipeline access hides the Company reference from members, not the other cells.
Uncopied values stay readable on the company under its existing archive access
rules. Restore takes the copy lock before the company row lock and, in the same
transaction as visibility, contact restore and email eligibility, copies the
legacy deal. A failed copy rolls restore back. The existing team domain exclusions
and consent-aware email history behavior remain in effect. Restores without
legacy values also take the global copy lock. A long-running copy can make one
time out (15 seconds when the caller has no statement timeout); the transaction
rolls back and can be retried. Skipping this lock needs a second source check and
transaction restart to handle late writers without reversing lock order.

The second-pass procedure `crm_retry_company_deal_copies()` runs only as a
top-level CALL, outside a transaction. It pages by company id, calls the same
copy with at most 100 explicit ids, and commits each batch. The nontransactional
SQLx migration consists of that single CALL. A restart is safe. Each batch skips
locked company rows and rechecks visibility under a share lock, preventing archive
from committing partway through its copy. Busy append pipelines are deferred after
five seconds; their source values remain readable for a later pass. Contention on
the global copy lock instead aborts the procedure before advancing its page;
rerun the CALL after the competing copy finishes. Earlier pages stay committed.
Restore uses
the strict form, so contention or validation failure cannot commit half a restore.

Property reads hide a company value only when the ledger proves its current value
was copied. Stage resolution follows the copy: the company's direct team Stage
wins, then its legacy mapping, then a case-insensitive match among the team's
options; only a team without customized stages uses the system label directly.
When a direct Stage supersedes the system value, that direct value must also
match its ledger snapshot. The resolved label must still match the recorded
label (ignoring case/outer whitespace): a rename is not proved by an unchanged
option id. A null recorded label never proves Stage was copied, even when the
same ledger records copied Owner or Revenue. These read checks do not relax
cleanup's stricter deletion proof below.
Other entity types are never hidden by company retirement. Company definition
listings use the ids recorded in `crm_retired_company_deal_definitions`, not a
property's display name. A same-name custom field absent from that record stays
visible, and contact/task catalogs keep their definitions even when companies
also used them. Value writes to the legacy fields remain frozen.

### Cleanup

Before removing any source value, run the bounded second pass and verify the
current value and stage label against its copy. A late write or a value skipped
on a lock must remain until copied. **Leave uncopied archived values alone.**
Keep their definitions/options, the ledger, retirement identities, pipeline
pointers and restore-copy operation while those values can still be restored.
Deleting a team definition cascades to all its values, including contact/task
values, so it cannot be removed while any such value remains.

The cleanup release replaces the scoped copy function to resolve column
identities and fixed Outcome/USD options once per team, then runs the bounded
retry before a separate `crm_cleanup_company_deal_values()` CALL. The cleanup
pages through the ledger in batches of 100, commits each page, and takes its own
advisory lock followed by the restore/copy lock before locking company rows.
Locked company rows are skipped; a busy source, mapping or option defers the
whole company. A restart repeats the exact checks safely.

Cleanup deletes a company's source snapshot together or keeps it all. Every
current deal field must equal the complete ledger snapshot, including its keys.
Stage also needs an exact current label match (including the team's legacy
mapping). A changed, missing, extra, locked or unresolved field retains the
whole snapshot, even when other fields were copied. This preserves the full
deal for a deferred retry and prevents partial deletion from looking like a
new snapshot on restore after a user removed the original pipeline entry.
A system Stage whose team has no settings row is also retained: there is no
row to lock against insertion of a new legacy mapping. Changes after the retry
remain stored. Cleanup runs after the deployed legacy-write freeze; row locks
protect existing rows, not arbitrary inserts of previously absent fields.
Existing pipeline entries are untouched,
including user edits or deletions after their original copy.

This release retains **all** definitions/options, the ledger, retirement identities,
pipeline pointers, and both copy operations. Even an empty team Stage definition
can still be needed to resolve an archived system Stage. Non-company values are
never deleted. Definition pruning and removal of the copy infrastructure are
left to a later release after remaining source values and deployed readers and
restore callers no longer need them.
