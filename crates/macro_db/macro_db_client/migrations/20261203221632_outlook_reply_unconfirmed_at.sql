SET LOCAL lock_timeout = '1s';

-- When the Outlook sync found an automatic reply still unconfirmed past its
-- timeout and started showing the calendar's issue. Readers used to show it
-- from the clock alone, which no change-log entry can carry, so a calendar
-- cache never saw it appear.
ALTER TABLE calendar_outlook_declines ADD COLUMN unconfirmed_at TIMESTAMPTZ;
