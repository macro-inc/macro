-- The agent teammate that made the call, when the call is billed to someone
-- else: an agent's model calls are its creator's AI usage (user_id), and
-- this column keeps them per teammate for its Costs and spending limits. No
-- foreign key: usage is kept after the agent is deleted. Nullable without a
-- default, so adding it rewrites nothing and deployed writers, which omit
-- it, keep working. Old rows stay NULL.
SET LOCAL lock_timeout = '5s';
ALTER TABLE ai_usage ADD COLUMN agent_user_id TEXT;
