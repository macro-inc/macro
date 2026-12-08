SET LOCAL lock_timeout = '5s';

-- Separate from the constraint change so validation takes only a
-- SHARE UPDATE EXCLUSIVE lock and does not block concurrent activity writes.
ALTER TABLE password_activity VALIDATE CONSTRAINT password_activity_source_check;
ALTER TABLE password_activity VALIDATE CONSTRAINT password_activity_source_channel_check;
