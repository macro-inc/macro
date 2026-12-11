-- What a manager's grant reaches: the requested scopes while a grant is
-- pending, the approved ones from then on. The constant default is
-- metadata-only and gives every existing grant all seven, so nothing an agent
-- already does stops; rows inserted by code from before scopes also get it
-- and are narrowed when approved. The table holds a handful of rows per
-- agent-person pair, so validating the check scans little.
-- The table sits on the API-key auth path: never queue behind a long query.
SET LOCAL lock_timeout = '3s';

ALTER TABLE account_manager_grants
    ADD COLUMN scopes text[] NOT NULL
        DEFAULT '{mail_read,mail_send,documents,tasks,channels,calendar,databases}';

ALTER TABLE account_manager_grants
    ADD CONSTRAINT account_manager_grants_scopes_known CHECK (
        cardinality(scopes) > 0
        AND scopes <@ '{mail_read,mail_send,documents,tasks,channels,calendar,databases}'::text[]
    );
