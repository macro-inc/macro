-- The lease of a CRM import run that a build with CRM create receipts took,
-- while every holder since the run's last fresh start wrote with receipts:
-- its owner and adoption count, when that holder released it, and when it
-- failed the run. An adopting build trusts the run's earlier CRM writes to
-- carry receipts only when the marker names the lease it takes over, and a
-- retry of a failed write only when the failure stamp is the run's last
-- update; a build from before the run marker moves the lease and updates the run
-- without touching the marker. Nullable columns with no default are added
-- without rewriting the table; older binaries never read or write them.
-- `lease_nonce` is minted by every take and adoption of this build, so a job
-- whose lease was taken again (by its own process too, for the same review
-- at the same adoption count) no longer matches it.
SET LOCAL lock_timeout = '5s';
ALTER TABLE import_run
    ADD COLUMN crm_receipts_owner uuid,
    ADD COLUMN crm_receipts_epoch smallint,
    ADD COLUMN crm_receipts_released_at timestamptz,
    ADD COLUMN crm_receipts_failed_at timestamptz,
    ADD COLUMN lease_nonce uuid;
