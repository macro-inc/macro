-- no-transaction
-- Exact ledger/value/label checks, committed in pages of at most 100 companies.
-- Restarting is safe; retained sources and restore-copy infrastructure stay live.
CALL crm_cleanup_company_deal_values();
