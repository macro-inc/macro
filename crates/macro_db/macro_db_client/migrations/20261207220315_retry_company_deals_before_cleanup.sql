-- no-transaction
-- Reconsider late writes and newly visible companies before deleting anything.
-- Each 100-company page commits; archived and contended sources stay intact.
CALL crm_retry_company_deal_copies();
