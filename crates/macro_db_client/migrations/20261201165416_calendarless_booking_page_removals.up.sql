SET LOCAL lock_timeout = '1s';

-- Keeps the personal booking pages that the next migration
-- (20261201170119_delete_unused_calendarless_booking_pages) deletes, so they can
-- be restored. In its own migration so its foreign key's lock on "User" is held
-- for the create only, not through the delete. A later migration drops it.
CREATE TABLE scheduling_profile_calendarless_removal (
    id uuid PRIMARY KEY,
    user_id text NOT NULL REFERENCES "User"(id) ON DELETE CASCADE,
    revision bigint NOT NULL,
    configuration jsonb NOT NULL,
    removed_at timestamptz NOT NULL DEFAULT now()
);
