-- The foreign key to "User" briefly locks it against writes; don't queue
-- behind a long transaction.
SET LOCAL lock_timeout = '5s';

-- Attempts to make a seated agent teammate's mailbox, which every agent has
-- from its creation: a row exists while an attempt is claimed or the last
-- one failed, and goes once the mailbox is made or released. The reconciler
-- claims an agent by putting retry_after past its lease; a failure records
-- why (last_failure) and puts the next attempt off, from 30 seconds to an
-- hour. last_failure is null while no attempt has failed. Rows go with their
-- account.
CREATE TABLE agent_mailbox_provisioning (
    user_id TEXT PRIMARY KEY REFERENCES "User"(id) ON DELETE CASCADE,
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    retry_after TIMESTAMPTZ NOT NULL,
    last_failure TEXT CHECK (last_failure IN (
        'mailbox_limit', 'provider_unavailable', 'rejected', 'key_refused',
        'teammates_off', 'internal'
    ))
);
