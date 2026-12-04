-- A session a thread mention of its owner's own agent opened is now followed by
-- its owner from creation, which lists it for them though it stays hidden.
-- Follow the existing ones too. Only sessions with a recorded origin qualify:
-- older ones (no source_id) cannot tell a mention from an assignment or a
-- direct prompt. Team agents (no owner_user_id) and system bots (no bots row)
-- are left out, as are an agent someone else owns and a deleted agent.
-- Archived sessions are included: they list in the owner's Archived view, and
-- again in Agents if restored, as a session followed at creation does.
-- Following grants nothing.
SET LOCAL lock_timeout = '5s';

INSERT INTO agent_session_follower (agent_session_id, user_id)
SELECT session.id, session.owner_id
FROM agent_session AS session
JOIN agent_session_source AS origin ON origin.id = session.source_id
JOIN bots AS bot ON bot.id = session.bot_id
JOIN "User" AS owner ON owner.id = session.owner_id
WHERE session.visibility = 'hidden'
  AND session.thread_id IS NOT NULL
  AND origin.kind = 'mentioned'
  AND bot.owner_user_id = session.owner_id
  AND bot.deleted_at IS NULL
ON CONFLICT DO NOTHING;
