-- Whether a drive froze the agent's whole unit, or its runtime pauses only
-- its own computer use (crates/computer_screen, guest_files.rs). The
-- default is what every harness before this one did: freeze. A constant
-- default only changes the catalog; the table holds one row per computer.
-- The ALTER takes an exclusive lock for a moment: give up rather than queue
-- behind a long transaction and stall every take-over behind it.
SET LOCAL lock_timeout = '5s';

ALTER TABLE computer_screen_driver_leases
    ADD COLUMN agent_frozen BOOLEAN NOT NULL DEFAULT true;
