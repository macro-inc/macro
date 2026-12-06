SET LOCAL lock_timeout = '5s';

-- The grace timer is the computer's daemon's (macrod on a person's computer,
-- the teammate guest daemon on an agent's), not macrod's alone. A rename of
-- the label only: rows keep their value.
ALTER TYPE computer_timer_kind RENAME VALUE 'macrod_missing' TO 'daemon_missing';
