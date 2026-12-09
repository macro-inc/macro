-- An agent teammate's computer enrolls through its guest daemon's claim and
-- no longer gets a harness pairing. Delete the pairings earlier enrollments
-- gave agent computers: pre-approved and never claimed, and since a computer
-- harness's pairing never expires, each stayed claimable. A person's
-- computer's pairing (no `agent_user_id`) and every claimed pairing stay.
-- Rerunning changes nothing. One row per agent computer, a few hundred at
-- most; the locks are held only to the end of this file.
SET LOCAL lock_timeout = '3s';
SET LOCAL statement_timeout = '30s';

DELETE FROM harness_pairing_requests pairing
USING harnesses harness, hosted_runtime computer
WHERE pairing.harness_id = harness.id
  AND harness.computer_id = computer.id
  AND computer.agent_user_id IS NOT NULL
  AND pairing.status = 'approved';
