-- no-transaction
-- The procedure commits batches of 100. Never wrap this CALL in a transaction:
-- a restart is idempotent and uncopied/archived source values remain readable.
CALL crm_retry_company_deal_copies();
