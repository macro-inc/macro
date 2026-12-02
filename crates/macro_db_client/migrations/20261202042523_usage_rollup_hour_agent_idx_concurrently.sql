-- no-transaction
-- Finds one agent teammate's hours of usage over a period (its month for the
-- Costs tab and the spending limit; usage_ledger::UsageTotals). Partial: only
-- teammates' use has an agent. Built CONCURRENTLY so records keep writing.
-- IF NOT EXISTS does not repair an INVALID index left by an interrupted
-- build: check `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('usage_rollup_hour_agent_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY usage_rollup_hour_agent_idx` before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS usage_rollup_hour_agent_idx
    ON usage_rollup_hour (agent_user_id, hour)
    WHERE agent_user_id IS NOT NULL;
