-- Account manager transparency: tell the managed person when a grant is
-- approved, claimed and first used, and let team admins turn account managers
-- off for their team.
SET LOCAL lock_timeout = '5s';

-- When off, nobody on the team can be managed: asking, approving and claiming
-- are refused, every grant on a member's account is revoked when it is turned
-- off, and a grant credential doesn't resolve for a member. A constant
-- default makes this a catalog-only change.
ALTER TABLE team ADD COLUMN account_managers_enabled boolean NOT NULL DEFAULT true;

-- The first request a claimed credential makes, recorded where the credential
-- resolves.
ALTER TABLE account_manager_grant_events
    DROP CONSTRAINT account_manager_grant_events_kind_check;
ALTER TABLE account_manager_grant_events
    ADD CONSTRAINT account_manager_grant_events_kind_check CHECK (
        kind IN (
            'requested',
            'approved',
            'declined',
            'claimed',
            'revoked',
            'expired',
            'replaced',
            'renewed',
            'firstUsed'
        )
    );

-- When the managed person was told about this event. Set once by the notice
-- sender for 'approved', 'claimed' and 'firstUsed'; the only column ever
-- updated on this otherwise append-only table. Events recorded before this
-- migration are marked told, so deploying it sends nothing old.
ALTER TABLE account_manager_grant_events ADD COLUMN notified_at timestamptz;
UPDATE account_manager_grant_events SET notified_at = occurred_at
WHERE kind IN ('approved', 'claimed');

CREATE INDEX account_manager_grant_events_unnotified
    ON account_manager_grant_events (id)
    WHERE notified_at IS NULL AND kind IN ('approved', 'claimed', 'firstUsed');
