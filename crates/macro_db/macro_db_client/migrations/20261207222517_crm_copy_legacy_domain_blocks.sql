-- no-transaction
-- Each batch commits at most 500 domain entries. A retry starts from the
-- beginning safely; existing entries and their timestamps are preserved.
-- Readers retain legacy exclusions throughout a rolling deploy, including
-- writes from an old server after this pass has visited a company.
CALL crm_materialize_legacy_domain_blocks();
