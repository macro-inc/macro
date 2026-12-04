-- no-transaction
-- The rollout pass lists each named release channel's computers every pass.
-- Most computers follow the default channel (NULL), which this index leaves
-- out. A single statement: CONCURRENTLY cannot run in a transaction. No IF
-- NOT EXISTS: a failed build leaves an INVALID index that makes the re-run
-- fail; drop it with DROP INDEX CONCURRENTLY first.
CREATE INDEX CONCURRENTLY hosted_runtime_runtime_channel
    ON hosted_runtime (runtime_channel)
    WHERE runtime_channel IS NOT NULL;
