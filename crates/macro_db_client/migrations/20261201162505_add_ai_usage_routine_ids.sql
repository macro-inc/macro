-- The routine a call was made for, so a run's and a routine's AI spend can
-- be summed: the routine, the top-level routine it rolls up to (the parent
-- of a sub-routine, itself otherwise), the run (which a condition check
-- shares with the run it decides; none for upkeep outside a run), and the
-- program step by index. No foreign keys: usage is kept after its routine
-- or run is deleted. Nullable without a default, so adding them rewrites
-- nothing and deployed writers, which omit them, keep working. Old rows
-- stay NULL.
SET LOCAL lock_timeout = '5s';
ALTER TABLE ai_usage
    ADD COLUMN routine_id UUID,
    ADD COLUMN routine_root_id UUID,
    ADD COLUMN routine_run_id UUID,
    ADD COLUMN routine_step SMALLINT;
