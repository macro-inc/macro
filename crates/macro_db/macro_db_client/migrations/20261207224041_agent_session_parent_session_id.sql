-- The session whose agent delegated this one's work to it: a subagent run, opened hidden
-- for the delegating ("parent") session and read back through it. NULL for every other
-- session. No foreign key, like agent_session_source's references: deleting a parent
-- must not lock or cascade through its runs. Nullable without a default, so adding it
-- rewrites nothing and deployed writers, which omit it, keep working.
SET LOCAL lock_timeout = '5s';
ALTER TABLE agent_session ADD COLUMN parent_session_id UUID;
